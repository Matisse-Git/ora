//! Box art from libretro's thumbnail collection (no account needed), on a background thread.
//!
//! Each console's pictures live in a GitHub repository, `libretro-thumbnails/<system>`, under
//! `Named_Boxarts/<game name>.png`, named the way No-Intro and Redump name games. The list
//! of names comes from GitHub's API once a month and is kept beside the art, so a game whose
//! file is named a little differently ("Zelda (Europe)", "Legend of Zelda, The (USA)") still
//! finds its picture. The art goes to `<art>/<console id>/<game file name>.png`, where
//! `Model::cover_file` looks for it; games that have none are remembered in `.missing`, so
//! they aren't asked about again unless asked to.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const API: &str = "https://api.github.com/repos/libretro-thumbnails";
const RAW: &str = "https://raw.githubusercontent.com/libretro-thumbnails";
const INDEX_AGE: Duration = Duration::from_secs(30 * 24 * 3600);

/// The thumbnail repositories for a console id: where its games' pictures are.
fn repos(console: &str) -> &'static [&'static str] {
    match console {
        "nes" => &["Nintendo_-_Nintendo_Entertainment_System"],
        "snes" => &["Nintendo_-_Super_Nintendo_Entertainment_System"],
        "n64" => &["Nintendo_-_Nintendo_64"],
        "gb" => &["Nintendo_-_Game_Boy", "Nintendo_-_Game_Boy_Color"],
        "gbc" => &["Nintendo_-_Game_Boy_Color", "Nintendo_-_Game_Boy"],
        "gba" => &["Nintendo_-_Game_Boy_Advance"],
        "genesis" => &["Sega_-_Mega_Drive_-_Genesis"],
        "ps1" => &["Sony_-_PlayStation"],
        _ => &[],
    }
}

/// A game that has no box art yet.
pub struct Wanted {
    pub console: &'static str,
    /// The game's file name without its extension.
    pub stem: String,
    /// Where its picture goes.
    pub dest: PathBuf,
}

#[derive(Default)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    /// Pictures saved so far.
    pub got: usize,
    pub finished: bool,
    /// Why nothing could be fetched, if so.
    pub failed: Option<String>,
}

pub struct Scraper {
    p: Arc<Mutex<Progress>>,
}

impl Scraper {
    /// Starts fetching. `again` also asks about games that had no art last time.
    pub fn start(wanted: Vec<Wanted>, again: bool) -> Scraper {
        let p = Arc::new(Mutex::new(Progress {
            total: wanted.len(),
            ..Progress::default()
        }));
        let q = p.clone();
        std::thread::spawn(move || run(wanted, again, &q));
        Scraper { p }
    }

    /// Games done so far, of how many; pictures saved; whether it has finished; why
    /// nothing could be fetched, if so.
    pub fn state(&self) -> (usize, usize, usize, bool, Option<String>) {
        let p = self.p.lock().unwrap_or_else(|e| e.into_inner());
        (p.done, p.total, p.got, p.finished, p.failed.clone())
    }
}

fn run(wanted: Vec<Wanted>, again: bool, p: &Mutex<Progress>) {
    let set = |f: &dyn Fn(&mut Progress)| f(&mut p.lock().unwrap_or_else(|e| e.into_inner()));
    let mut consoles: Vec<&'static str> = wanted.iter().map(|w| w.console).collect();
    consoles.dedup();
    let mut got = 0;
    let mut error = None;
    for console in consoles {
        let games: Vec<&Wanted> = wanted.iter().filter(|w| w.console == console).collect();
        let Some(dir) = games[0].dest.parent().map(Path::to_path_buf) else {
            continue;
        };
        let _ = std::fs::create_dir_all(&dir);
        let missing_file = dir.join(".missing");
        let mut missing: HashSet<String> = if again {
            HashSet::new()
        } else {
            std::fs::read_to_string(&missing_file)
                .unwrap_or_default()
                .lines()
                .map(str::to_string)
                .collect()
        };
        let indexes: Vec<(&str, Vec<String>)> = repos(console)
            .iter()
            .filter_map(|r| match index(&dir, r) {
                Ok(names) => Some((*r, names)),
                Err(e) => {
                    eprintln!("ora: box art: no list for {r}: {e}");
                    error = Some(e);
                    None
                }
            })
            .collect();
        for w in games {
            if !missing.contains(&w.stem) && !indexes.is_empty() {
                let pick = indexes
                    .iter()
                    .find_map(|(repo, names)| best(&w.stem, names).map(|n| (*repo, n)));
                match pick {
                    Some((repo, name)) => match download(repo, &name, &w.dest) {
                        Ok(()) => {
                            got += 1;
                            set(&|p| p.got += 1);
                        }
                        Err(e) => {
                            eprintln!("ora: box art: {name}: {e}");
                            error = Some(e);
                        }
                    },
                    None => {
                        missing.insert(w.stem.clone());
                    }
                }
            }
            set(&|p| p.done += 1);
        }
        if !indexes.is_empty() {
            let mut v: Vec<&String> = missing.iter().collect();
            v.sort();
            let text: String = v.iter().map(|s| format!("{s}\n")).collect();
            let _ = std::fs::write(&missing_file, text);
        }
    }
    eprintln!("ora: box art: {got} found");
    set(&|p| {
        p.finished = true;
        if got == 0 {
            p.failed = error.clone();
        }
    });
}

/// The picture names of a repository, from `.index-<repo>` if it is under a month old.
fn index(dir: &Path, repo: &str) -> Result<Vec<String>, String> {
    let cache = dir.join(format!(".index-{repo}"));
    let fresh = std::fs::metadata(&cache)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < INDEX_AGE);
    if fresh {
        if let Ok(s) = std::fs::read_to_string(&cache) {
            return Ok(s.lines().map(str::to_string).collect());
        }
    }
    let root = get(&format!("{API}/{repo}/git/trees/master"))?;
    let sha = tree_sha(&root, "Named_Boxarts").ok_or("no Named_Boxarts")?;
    let tree = get(&format!("{API}/{repo}/git/trees/{sha}"))?;
    let names: Vec<String> = strings_after(&tree, "\"path\":")
        .into_iter()
        .filter(|n| n.ends_with(".png"))
        .collect();
    if names.is_empty() {
        return Err("empty list".into());
    }
    let text: String = names.iter().map(|n| format!("{n}\n")).collect();
    let _ = std::fs::write(&cache, text);
    Ok(names)
}

fn get(url: &str) -> Result<String, String> {
    let out = crate::update::curl(url)
        .args(["-H", "Accept: application/vnd.github+json", "-A", "ora"])
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Saves a picture. Pictures shared by several names are git symlinks, which GitHub serves
/// as the target's path: those are followed (a few times at most).
fn download(repo: &str, name: &str, dest: &Path) -> Result<(), String> {
    let part = dest.with_extension("png.part");
    let mut path = format!("Named_Boxarts/{name}");
    for _ in 0..4 {
        let url = format!(
            "{RAW}/{repo}/master/{}",
            path.split('/').map(encode).collect::<Vec<_>>().join("/")
        );
        let out = crate::update::curl(&url)
            .args(["--max-time", "60", "-o"])
            .arg(&part)
            .output()
            .map_err(|e| format!("curl: {e}"))?;
        let body = std::fs::read(&part).unwrap_or_default();
        if !out.status.success() {
            let _ = std::fs::remove_file(&part);
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        if body.starts_with(b"\x89PNG") {
            return std::fs::rename(&part, dest).map_err(|e| e.to_string());
        }
        let _ = std::fs::remove_file(&part);
        let target = String::from_utf8_lossy(&body).trim().to_string();
        if body.len() > 512 || target.is_empty() {
            return Err("not a picture".into());
        }
        path = follow(&path, &target);
    }
    Err("too many links".into())
}

/// Where a symlink at `link` pointing to `target` (relative to its folder) leads.
fn follow(link: &str, target: &str) -> String {
    let mut parts: Vec<&str> = link.split('/').collect();
    parts.pop();
    for p in target.split('/') {
        match p {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            p => parts.push(p),
        }
    }
    parts.join("/")
}

/// The sha of a tree entry in a GitHub tree listing.
fn tree_sha(json: &str, path: &str) -> Option<String> {
    let at = json.find(&format!("\"path\":\"{path}\""))?;
    strings_after(&json[at..], "\"sha\":").into_iter().next()
}

/// Every JSON string that follows `key` (as `key"…"`), unescaped.
pub(crate) fn strings_after(json: &str, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = json;
    while let Some(i) = rest.find(key) {
        rest = rest[i + key.len()..].trim_start();
        let Some(body) = rest.strip_prefix('"') else {
            continue;
        };
        let mut s = String::new();
        let mut chars = body.char_indices();
        let mut end = body.len();
        while let Some((j, c)) = chars.next() {
            match c {
                '"' => {
                    end = j + 1;
                    break;
                }
                '\\' => match chars.next().map(|x| x.1) {
                    Some('n') => s.push('\n'),
                    Some('t') => s.push('\t'),
                    Some('u') => {
                        let hex: String = (0..4).filter_map(|_| chars.next().map(|x| x.1)).collect();
                        if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                            s.push(c);
                        }
                    }
                    Some(c) => s.push(c),
                    None => {}
                },
                c => s.push(c),
            }
        }
        out.push(s);
        rest = &body[end.min(body.len())..];
    }
    out
}

/// Percent-encodes everything but unreserved characters.
pub(crate) fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The name libretro gives a game's picture: these characters become `_`.
fn thumb_name(stem: &str) -> String {
    stem.chars()
        .map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c })
        .collect()
}

/// A title reduced to letters and digits, without tags in brackets and without "The".
fn plain(name: &str) -> String {
    let mut s = String::new();
    let mut depth = 0;
    for c in name.trim_end_matches(".png").chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ if depth == 0 => s.push(c.to_ascii_lowercase()),
            _ => {}
        }
    }
    let s = s.replace(", the", "").replace("&", "and").replace('_', "and");
    let s = s.trim().strip_prefix("the ").unwrap_or(s.trim()).to_string();
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The tags in brackets: "(USA, Europe) (Rev 1)" gives usa, europe, rev 1.
fn tags(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0;
    for c in name.chars() {
        match c {
            '(' | '[' => {
                depth += 1;
                cur.clear();
            }
            ')' | ']' => {
                depth -= 1;
                out.extend(cur.split(',').map(|t| t.trim().to_lowercase()));
            }
            _ if depth > 0 => cur.push(c),
            _ => {}
        }
    }
    out
}

/// The best picture for a game file: the same name, or else the same title, preferring
/// the file's own regions, then USA, World and Europe, and never betas or demos.
fn best(stem: &str, names: &[String]) -> Option<String> {
    let exact = format!("{}.png", thumb_name(stem));
    if names.iter().any(|n| *n == exact) {
        return Some(exact);
    }
    let want = plain(stem);
    if want.is_empty() {
        return None;
    }
    let mine = tags(stem);
    let score = |n: &str| {
        let t = tags(n);
        let mut s = 0.0f32;
        for tag in &t {
            s += match tag.as_str() {
                _ if mine.contains(tag) => 4.0,
                "usa" => 3.0,
                "world" => 2.0,
                "europe" => 1.0,
                x if ["beta", "proto", "demo", "sample", "pirate", "unl"]
                    .iter()
                    .any(|b| x.starts_with(b)) =>
                {
                    -10.0
                }
                _ => -0.1,
            };
        }
        s
    };
    names
        .iter()
        .filter(|n| plain(n) == want)
        .max_by(|a, b| score(a).total_cmp(&score(b)))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn matches_names() {
        let n = names(&[
            "Legend of Zelda, The - A Link to the Past (USA).png",
            "Legend of Zelda, The - A Link to the Past (Europe).png",
            "Super Mario World (USA).png",
            "Super Mario World (Japan).png",
            "Super Mario World (USA) (Beta).png",
            "Mario _ Luigi (USA).png",
        ]);
        assert_eq!(best("Super Mario World (USA)", &n).unwrap(), "Super Mario World (USA).png");
        assert_eq!(best("Super Mario World", &n).unwrap(), "Super Mario World (USA).png");
        assert_eq!(
            best("The Legend of Zelda - A Link to the Past (E) [!]", &n).unwrap(),
            "Legend of Zelda, The - A Link to the Past (USA).png"
        );
        assert_eq!(
            best("Legend of Zelda, The - A Link to the Past (Europe)", &n).unwrap(),
            "Legend of Zelda, The - A Link to the Past (Europe).png"
        );
        assert_eq!(best("Mario & Luigi (USA)", &n).unwrap(), "Mario _ Luigi (USA).png");
        assert!(best("Tetris", &n).is_none());
    }

    #[test]
    fn reads_tree_json() {
        let j = r#"{"sha":"x","tree":[{"path":"Named_Boxarts","mode":"040000","type":"tree","sha":"abc123"},{"path":"Named_Snaps","sha":"def"}]}"#;
        assert_eq!(tree_sha(j, "Named_Boxarts").unwrap(), "abc123");
        let t = r#"[{"path":"A \"B\" & C.png","sha":"1"}]"#;
        assert_eq!(strings_after(t, "\"path\":"), vec!["A \"B\" & C.png".to_string()]);
        assert_eq!(encode("Mario (USA).png"), "Mario%20%28USA%29.png");
        assert_eq!(follow("Named_Boxarts/A (USA).png", "B (USA).png"), "Named_Boxarts/B (USA).png");
        assert_eq!(follow("Named_Boxarts/A.png", "../Named_Snaps/B.png"), "Named_Snaps/B.png");
    }
}
