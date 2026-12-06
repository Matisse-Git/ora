//! A USB drive in the USB-C port: a thread notices it, mounts its first partition, and
//! unmounts it when it's ejected or pulled out. Only disks on the USB bus count, so the
//! handheld's own storage (also an `sd*` disk) is never touched.
//!
//! Elsewhere, `ORA_USB=<folder>` stands in for a drive while that folder exists.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Drive {
    pub dir: PathBuf,
}

pub struct Usb {
    st: Arc<Mutex<Option<Drive>>>,
    tx: Sender<()>,
}

impl Usb {
    pub fn start() -> Usb {
        let st = Arc::new(Mutex::new(None));
        let (tx, rx) = channel();
        let s = st.clone();
        std::thread::spawn(move || watch(s, rx));
        Usb { st, tx }
    }

    /// The drive, while one is plugged in and mounted.
    pub fn drive(&self) -> Option<Drive> {
        self.st.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Writes everything out and unmounts; the drive stays away until it's plugged in again.
    pub fn eject(&self) {
        let _ = self.tx.send(());
    }
}

fn set(st: &Mutex<Option<Drive>>, d: Option<Drive>) {
    *st.lock().unwrap_or_else(|e| e.into_inner()) = d;
}

#[cfg(not(target_os = "linux"))]
fn watch(st: Arc<Mutex<Option<Drive>>>, rx: Receiver<()>) {
    let mut ejected = false;
    loop {
        let dir = std::env::var_os("ORA_USB").map(PathBuf::from).filter(|d| d.is_dir());
        if rx.try_recv().is_ok() {
            ejected = true;
        }
        if dir.is_none() {
            ejected = false;
        }
        set(&st, dir.filter(|_| !ejected).map(|dir| Drive { dir }));
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(target_os = "linux")]
fn watch(st: Arc<Mutex<Option<Drive>>>, rx: Receiver<()>) {
    use std::process::Command;
    let dir = ["/run/usb", "/tmp/usb"]
        .iter()
        .map(PathBuf::from)
        .find(|d| std::fs::create_dir_all(d).is_ok())
        .unwrap_or_else(|| PathBuf::from("/tmp/usb"));
    // The disk mounted now, and one ejected that is still plugged in.
    let mut mounted: Option<String> = None;
    let mut ejected: Option<String> = None;
    loop {
        let disk = usb_disk();
        if rx.try_recv().is_ok() {
            if mounted.take().is_some() {
                set(&st, None);
                let _ = Command::new("sync").status();
                let _ = Command::new("umount").arg(&dir).status();
                ejected = disk.clone();
            }
        }
        if ejected.is_some() && ejected != disk {
            ejected = None;
        }
        match (&mounted, &disk) {
            (Some(m), d) if d.as_ref() != Some(m) => {
                // Pulled out: let go of the mount; a copy to it fails on its own.
                set(&st, None);
                let _ = Command::new("umount").args(["-l"]).arg(&dir).status();
                mounted = None;
            }
            (None, Some(d)) if ejected.as_ref() != Some(d) => {
                let dev = partition(d);
                let ok = ["", "exfat", "vfat", "ntfs3", "ext4"].iter().any(|t| {
                    let mut c = Command::new("mount");
                    if !t.is_empty() {
                        c.args(["-t", t]);
                    }
                    if matches!(*t, "exfat" | "vfat") {
                        c.args(["-o", "noatime,umask=0"]);
                    }
                    c.arg(&dev).arg(&dir).status().is_ok_and(|s| s.success())
                });
                if ok {
                    mounted = Some(d.clone());
                    set(&st, Some(Drive { dir: dir.clone() }));
                } else {
                    eprintln!("ora: usb: can't mount {dev}");
                    ejected = Some(d.clone());
                }
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
}

/// The first disk on the USB bus, as `sda`.
#[cfg(target_os = "linux")]
fn usb_disk() -> Option<String> {
    let mut v: Vec<String> = std::fs::read_dir("/sys/block")
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("sd"))
        .filter(|n| {
            std::fs::read_link(format!("/sys/block/{n}"))
                .is_ok_and(|l| l.to_string_lossy().contains("/usb"))
        })
        .filter(|n| {
            std::fs::read_to_string(format!("/sys/block/{n}/size"))
                .is_ok_and(|s| s.trim() != "0")
        })
        .collect();
    v.sort();
    v.into_iter().next()
}

/// The disk's first partition, or the disk itself if it has none.
#[cfg(target_os = "linux")]
fn partition(disk: &str) -> String {
    let p1 = format!("{disk}1");
    if std::path::Path::new(&format!("/sys/block/{disk}/{p1}")).exists() {
        format!("/dev/{p1}")
    } else {
        format!("/dev/{disk}")
    }
}
