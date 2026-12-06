//! Files on the card and on a USB drive: listing folders, and copying and moving in a
//! thread so the screen keeps going. Half-copied files are written as `<name>.part` and
//! renamed when whole, so a stopped copy never leaves a file that looks finished.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Folder,
    Game,
    Picture,
    Video,
    Text,
    Other,
}

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub kind: Kind,
    pub size: u64,
    pub changed: Option<SystemTime>,
}

/// Files ora keeps for itself: dot files (`.missing`, `.index-…`) and half copies.
pub fn hidden(name: &str) -> bool {
    name.starts_with('.') || name.ends_with(".part")
}

fn ext(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

pub fn kind_of(p: &Path, dir: bool) -> Kind {
    if dir {
        return Kind::Folder;
    }
    let e = ext(p);
    match e.as_str() {
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp" => Kind::Picture,
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v" => Kind::Video,
        "txt" | "conf" | "cfg" | "ini" | "log" | "md" | "json" | "xml" | "nfo" => Kind::Text,
        _ if crate::model::CONSOLE_IDS
            .iter()
            .any(|c| crate::model::extensions(c).contains(&e.as_str())) =>
        {
            Kind::Game
        }
        _ => Kind::Other,
    }
}

/// A folder's files and folders, folders first, then by name. Hidden files are left out.
pub fn list(dir: &Path) -> std::io::Result<Vec<Entry>> {
    let mut v: Vec<Entry> = std::fs::read_dir(dir)?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if hidden(&name) {
                return None;
            }
            let path = e.path();
            let md = std::fs::metadata(&path).ok();
            let is_dir = md.as_ref().is_some_and(|m| m.is_dir());
            Some(Entry {
                kind: kind_of(&path, is_dir),
                size: md.as_ref().map_or(0, |m| if is_dir { 0 } else { m.len() }),
                changed: md.and_then(|m| m.modified().ok()),
                name,
                path,
            })
        })
        .collect();
    v.sort_by(|a, b| {
        (a.kind != Kind::Folder)
            .cmp(&(b.kind != Kind::Folder))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(v)
}

/// How many files are in `dir` and the folders in it, hidden ones aside.
pub fn count(dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .filter(|e| !hidden(&e.file_name().to_string_lossy()))
        .map(|e| {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                count(&e.path())
            } else {
                1
            }
        })
        .sum()
}

/// The bytes in a file, or in a folder and everything in it.
pub fn size(p: &Path) -> u64 {
    let Ok(md) = std::fs::symlink_metadata(p) else {
        return 0;
    };
    if !md.is_dir() {
        return md.len();
    }
    std::fs::read_dir(p)
        .map(|rd| rd.flatten().map(|e| size(&e.path())).sum())
        .unwrap_or(0)
}

/// Deletes a file, or a folder and everything in it.
pub fn remove(p: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(p)?.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
}

/// `dir/name`, or `dir/name (2).ext` and so on if that is taken.
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().map_or(name.to_string(), |s| s.to_string_lossy().into_owned());
    let dot = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}){dot}")))
        .find(|p| !p.exists())
        .unwrap()
}

/// A name someone typed is usable for a file: not empty, no slashes, not `.` or `..`.
pub fn name_ok(s: &str) -> bool {
    let s = s.trim();
    !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', '\0'])
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Copy,
    Move,
}

#[derive(Default)]
struct Progress {
    done: u64,
    total: u64,
    end: Option<Result<usize, String>>,
}

/// A copy or move running in its own thread.
pub struct Worker {
    pub op: Op,
    pub what: String,
    st: Arc<Mutex<Progress>>,
    stop: Arc<AtomicBool>,
}

impl Worker {
    /// Copies or moves `items` into `dest`. A name already there is replaced, or with
    /// `keep_both` the new one gets a free name.
    pub fn start(op: Op, items: Vec<PathBuf>, dest: PathBuf, keep_both: bool, what: String) -> Worker {
        let st = Arc::new(Mutex::new(Progress::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (s, halt) = (st.clone(), stop.clone());
        std::thread::spawn(move || {
            let total = items.iter().map(|p| size(p)).sum();
            s.lock().unwrap_or_else(|e| e.into_inner()).total = total;
            let r = run(op, &items, &dest, keep_both, &s, &halt);
            s.lock().unwrap_or_else(|e| e.into_inner()).end = Some(r);
        });
        Worker { op, what, st, stop }
    }

    /// How far along, 0 to 1, and how it ended once it has: the number of items done,
    /// or what went wrong.
    pub fn progress(&self) -> (f32, Option<Result<usize, String>>) {
        let s = self.st.lock().unwrap_or_else(|e| e.into_inner());
        let f = if s.total == 0 {
            0.0
        } else {
            (s.done as f64 / s.total as f64) as f32
        };
        (f.min(1.0), s.end.clone())
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn run(
    op: Op,
    items: &[PathBuf],
    dest: &Path,
    keep_both: bool,
    st: &Mutex<Progress>,
    stop: &AtomicBool,
) -> Result<usize, String> {
    let mut n = 0;
    for src in items {
        let Some(name) = src.file_name().map(|s| s.to_string_lossy().into_owned()) else {
            continue;
        };
        if dest.starts_with(src) {
            return Err("A folder can't go inside itself".into());
        }
        let mut target = dest.join(&name);
        if target == *src {
            if op == Op::Move {
                n += 1;
                continue;
            }
            target = free_name(dest, &name);
        } else if target.exists() {
            if keep_both {
                target = free_name(dest, &name);
            } else {
                remove(&target).map_err(|e| why(&e))?;
            }
        }
        if op == Op::Move && std::fs::rename(src, &target).is_ok() {
            st.lock().unwrap_or_else(|e| e.into_inner()).done += size(&target);
            n += 1;
            continue;
        }
        copy_tree(src, &target, st, stop)?;
        if op == Op::Move {
            remove(src).map_err(|e| why(&e))?;
        }
        n += 1;
    }
    Ok(n)
}

fn why(e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::StorageFull || e.raw_os_error() == Some(28) {
        "Not enough space".into()
    } else if e.kind() == std::io::ErrorKind::Interrupted {
        "Stopped".into()
    } else {
        eprintln!("ora: files: {e}");
        "Couldn't finish".into()
    }
}

fn copy_tree(src: &Path, dst: &Path, st: &Mutex<Progress>, stop: &AtomicBool) -> Result<(), String> {
    let md = std::fs::metadata(src).map_err(|e| why(&e))?;
    if md.is_dir() {
        std::fs::create_dir_all(dst).map_err(|e| why(&e))?;
        let rd = std::fs::read_dir(src).map_err(|e| why(&e))?;
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().ends_with(".part") {
                continue;
            }
            copy_tree(&e.path(), &dst.join(e.file_name()), st, stop)?;
        }
        return Ok(());
    }
    let mut part = dst.as_os_str().to_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    let r = copy_file(src, &part, st, stop).and_then(|()| std::fs::rename(&part, dst));
    if let Err(e) = r {
        let _ = std::fs::remove_file(&part);
        return Err(why(&e));
    }
    Ok(())
}

fn copy_file(src: &Path, dst: &Path, st: &Mutex<Progress>, stop: &AtomicBool) -> std::io::Result<()> {
    let mut i = std::fs::File::open(src)?;
    let mut o = std::fs::File::create(dst)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        let n = i.read(&mut buf)?;
        if n == 0 {
            break;
        }
        o.write_all(&buf[..n])?;
        st.lock().unwrap_or_else(|e| e.into_inner()).done += n as u64;
    }
    o.sync_all()
}

/// Runs `f` in a thread; `get` has its answer once it is done.
pub struct Later<T> {
    slot: Arc<Mutex<Option<T>>>,
}

impl<T: Send + 'static> Later<T> {
    pub fn start(f: impl FnOnce() -> T + Send + 'static) -> Later<T> {
        let slot = Arc::new(Mutex::new(None));
        let s = slot.clone();
        std::thread::spawn(move || {
            let v = f();
            *s.lock().unwrap_or_else(|e| e.into_inner()) = Some(v);
        });
        Later { slot }
    }

    pub fn get(&self) -> Option<T>
    where
        T: Clone,
    {
        self.slot.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ora-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn lists_folders_first_without_hidden() {
        let d = tmp("list");
        std::fs::write(d.join("b.sfc"), b"x").unwrap();
        std::fs::write(d.join(".missing"), b"").unwrap();
        std::fs::write(d.join("a.png.part"), b"").unwrap();
        std::fs::create_dir(d.join("zeta")).unwrap();
        std::fs::write(d.join("A note.txt"), b"hi").unwrap();
        let v = list(&d).unwrap();
        let names: Vec<_> = v.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["zeta", "A note.txt", "b.sfc"]);
        assert_eq!(v[2].kind, Kind::Game);
        assert_eq!(v[1].kind, Kind::Text);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn copies_and_moves() {
        let d = tmp("copy");
        let (a, b) = (d.join("a"), d.join("b"));
        std::fs::create_dir_all(a.join("sub")).unwrap();
        std::fs::write(a.join("sub").join("f.bin"), vec![7u8; 3_000_000]).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let w = Worker::start(Op::Copy, vec![a.join("sub")], b.clone(), false, String::new());
        let end = loop {
            if let (_, Some(e)) = w.progress() {
                break e;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(end, Ok(1));
        assert_eq!(std::fs::metadata(b.join("sub").join("f.bin")).unwrap().len(), 3_000_000);
        // A second copy keeps both.
        let w = Worker::start(Op::Copy, vec![a.join("sub")], b.clone(), true, String::new());
        while w.progress().1.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(b.join("sub (2)").join("f.bin").is_file());
        let w = Worker::start(Op::Move, vec![a.join("sub")], b.join("sub"), true, String::new());
        while w.progress().1.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!a.join("sub").exists());
        assert!(b.join("sub").join("sub").join("f.bin").is_file());
        // Into itself: refused.
        let w = Worker::start(Op::Move, vec![b.join("sub")], b.join("sub").join("sub"), false, String::new());
        while w.progress().1.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(w.progress().1.unwrap().is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn free_names() {
        let d = tmp("free");
        std::fs::write(d.join("x.gba"), b"").unwrap();
        std::fs::write(d.join("x (2).gba"), b"").unwrap();
        assert_eq!(free_name(&d, "x.gba"), d.join("x (3).gba"));
        assert_eq!(free_name(&d, "y.gba"), d.join("y.gba"));
        assert!(name_ok("Ember Keep.sfc") && !name_ok("a/b") && !name_ok(" ") && !name_ok(".."));
        let _ = std::fs::remove_dir_all(&d);
    }
}
