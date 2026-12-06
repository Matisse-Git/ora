//! Software updates over Wi-Fi.
//!
//! Every image build publishes a GitHub release (`build-<n>`) with the system
//! (`system.squashfs`), the kernel (`Image`), the devicetrees (`dtbs.tar`) and `update.txt`,
//! which lists each with its size and SHA-256. The card has two system partitions,
//! `ora-system` (A) and `ora-system-b` (B): an update is written to the one not running,
//! with its kernel beside the other's on the boot partition (`Image`, `Image-b`), and then
//! the boot entries are pointed at it. The one that was running stays, as the entry
//! "ora (before the update)", until the next update overwrites it.
//!
//! Downloads go through `curl`. On Windows the check is real but installing is only acted
//! out, to try the screens.

use sha2::{Digest, Sha256};
use std::io::Read;
use std::sync::{Arc, Mutex};

const RELEASES: &str = "https://github.com/Matisse-Git/ora/releases";

#[derive(Clone, PartialEq, Debug)]
pub enum Phase {
    Idle,
    Checking,
    UpToDate,
    Available(u32),
    /// Downloading and writing build `.0`, `.1` of the way.
    Installing(u32, f32),
    /// Installed: it starts with the next restart.
    Ready(u32),
    Failed(String),
}

#[derive(Clone, Debug)]
struct Part {
    size: u64,
    sha: String,
}

#[derive(Clone, Debug)]
struct Manifest {
    build: u32,
    system: Part,
    kernel: Part,
    dtbs: Part,
}

pub struct Updater {
    phase: Arc<Mutex<Phase>>,
    manifest: Arc<Mutex<Option<Manifest>>>,
}

/// This system's build number and commit, from `/etc/ora-release`. 0 for a build made
/// anywhere else.
pub fn current() -> (u32, String) {
    let s = std::fs::read_to_string("/etc/ora-release").unwrap_or_default();
    let get = |k: &str| {
        s.lines()
            .find_map(|l| l.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
            .map(|v| v.trim().to_string())
    };
    (
        get("build").and_then(|b| b.parse().ok()).unwrap_or(0),
        get("commit").unwrap_or_default(),
    )
}

impl Updater {
    pub fn new() -> Updater {
        Updater {
            phase: Arc::new(Mutex::new(Phase::Idle)),
            manifest: Arc::new(Mutex::new(None)),
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase.lock().map(|p| p.clone()).unwrap_or(Phase::Idle)
    }

    fn busy(&self) -> bool {
        matches!(self.phase(), Phase::Checking | Phase::Installing(..))
    }

    /// Asks GitHub for the newest build, in the background.
    pub fn check(&self) {
        if self.busy() || matches!(self.phase(), Phase::Ready(_)) {
            return;
        }
        set(&self.phase, Phase::Checking);
        let (phase, manifest) = (self.phase.clone(), self.manifest.clone());
        std::thread::spawn(move || {
            let next = match fetch_manifest() {
                Ok(m) => {
                    let mine = current().0;
                    let p = if m.build > mine {
                        Phase::Available(m.build)
                    } else {
                        Phase::UpToDate
                    };
                    eprintln!(
                        "ora: update: build {} is the newest, this is {mine}",
                        m.build
                    );
                    if let Ok(mut x) = manifest.lock() {
                        *x = Some(m);
                    }
                    p
                }
                Err(e) => {
                    eprintln!("ora: update: can't check: {e}");
                    Phase::Failed("Couldn't check".to_string())
                }
            };
            set(&phase, next);
        });
    }

    /// Downloads and installs the build the last check found, in the background.
    pub fn install(&self) {
        let Some(m) = self.manifest.lock().ok().and_then(|m| m.clone()) else {
            return;
        };
        if self.busy() {
            return;
        }
        set(&self.phase, Phase::Installing(m.build, 0.0));
        let phase = self.phase.clone();
        std::thread::spawn(move || {
            let next = match install(&m, &phase) {
                Ok(()) => {
                    eprintln!("ora: update: build {} is installed", m.build);
                    Phase::Ready(m.build)
                }
                Err(e) => {
                    eprintln!("ora: update: build {} failed: {e}", m.build);
                    Phase::Failed(e)
                }
            };
            set(&phase, next);
        });
    }
}

fn set(phase: &Mutex<Phase>, p: Phase) {
    if let Ok(mut x) = phase.lock() {
        *x = p;
    }
}

/// curl, quiet but failing on HTTP errors, following GitHub's redirects to its storage.
pub(crate) fn curl(url: &str) -> std::process::Command {
    let mut c = std::process::Command::new("curl");
    c.args(["-fsSL", "--retry", "3", "--connect-timeout", "15", url]);
    c
}

fn fetch_manifest() -> Result<Manifest, String> {
    let out = curl(&format!("{RELEASES}/latest/download/update.txt"))
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    parse(&String::from_utf8_lossy(&out.stdout)).ok_or_else(|| "bad update.txt".to_string())
}

fn parse(s: &str) -> Option<Manifest> {
    let mut build = None;
    let (mut system, mut kernel, mut dtbs) = (None, None, None);
    for l in s.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        let part = || {
            Some(Part {
                size: w.get(1)?.parse().ok()?,
                sha: w.get(2)?.to_lowercase(),
            })
        };
        match w.first().copied() {
            Some("build") => build = w.get(1).and_then(|b| b.parse().ok()),
            Some("system") => system = part(),
            Some("kernel") => kernel = part(),
            Some("dtbs") => dtbs = part(),
            _ => {}
        }
    }
    Some(Manifest {
        build: build?,
        system: system?,
        kernel: kernel?,
        dtbs: dtbs?,
    })
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Streams `url` into `out`, checking its size and SHA-256 against `p` and reporting how
/// far it is through `progress(bytes)`.
fn download(
    url: &str,
    p: &Part,
    out: &mut dyn std::io::Write,
    progress: &mut dyn FnMut(u64),
) -> Result<(), String> {
    let mut child = curl(url)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("curl: {e}"))?;
    let mut src = child.stdout.take().ok_or("curl: no output")?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut got = 0u64;
    loop {
        let n = src.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if got > p.size {
            let _ = child.kill();
            return Err("bigger than it should be".to_string());
        }
        hash.update(&buf[..n]);
        out.write_all(&buf[..n])
            .map_err(|e| format!("can't write: {e}"))?;
        progress(got);
    }
    let ok = child.wait().map(|s| s.success()).unwrap_or(false);
    if !ok || got != p.size {
        return Err(format!("download stopped at {got} of {} bytes", p.size));
    }
    if hex(&hash.finalize()) != p.sha {
        return Err("the download is damaged".to_string());
    }
    out.flush().map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
fn install(m: &Manifest, phase: &Mutex<Phase>) -> Result<(), String> {
    use std::io::Write;
    use std::path::Path;

    const A: &str = "6f72612d-7379-4000-8000-000000000002";
    const B: &str = "6f72612d-7379-4000-8000-000000000003";
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let on_b = cmdline.contains(B);
    let (old_uuid, new_uuid) = if on_b { (B, A) } else { (A, B) };
    let new_part = if on_b { "ora-system" } else { "ora-system-b" };
    let new_kernel = if on_b { "Image" } else { "Image-b" };

    let dev = partition(new_part).ok_or("Flash the new card image once")?;
    let room = std::fs::read_to_string(format!("/sys/class/block/{dev}/size"))
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map_or(0, |s| s * 512);
    if m.system.size > room {
        return Err("The update doesn't fit".to_string());
    }
    let total = (m.system.size + m.kernel.size + m.dtbs.size) as f32;
    let report = |done: u64| set(phase, Phase::Installing(m.build, done as f32 / total));
    let url = |f: &str| format!("{RELEASES}/download/build-{}/{f}", m.build);

    // The system, straight onto the partition that isn't running.
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .open(format!("/dev/{dev}"))
            .map_err(|e| format!("can't open /dev/{dev}: {e}"))?;
        download(&url("system.squashfs"), &m.system, &mut f, &mut |n| {
            report(n)
        })
        .map_err(|e| format!("system: {e}"))?;
        f.sync_all().map_err(|e| e.to_string())?;
    }

    // Its kernel, beside the running one.
    let boot = Path::new("/boot");
    let tmp = boot.join(format!("{new_kernel}.new"));
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| format!("kernel: {e}"))?;
        let base = m.system.size;
        download(&url("Image"), &m.kernel, &mut f, &mut |n| report(base + n))
            .map_err(|e| format!("kernel: {e}"))?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, boot.join(new_kernel)).map_err(|e| format!("kernel: {e}"))?;

    // The devicetrees, shared by both.
    {
        let mut tar = Vec::new();
        let base = m.system.size + m.kernel.size;
        download(&url("dtbs.tar"), &m.dtbs, &mut tar, &mut |n| {
            report(base + n)
        })
        .map_err(|e| format!("devicetrees: {e}"))?;
        std::fs::write("/tmp/dtbs.tar", &tar).map_err(|e| e.to_string())?;
        let ok = std::process::Command::new("tar")
            .args(["-xf", "/tmp/dtbs.tar", "-C", "/boot"])
            .status()
            .is_ok_and(|s| s.success());
        let _ = std::fs::remove_file("/tmp/dtbs.tar");
        if !ok {
            return Err("devicetrees: can't unpack".to_string());
        }
    }

    // The boot entries: the new system first, the old one kept as a way back.
    let entries = boot.join("loader/entries");
    let read = |n: &str| std::fs::read_to_string(entries.join(n)).map_err(|e| format!("{n}: {e}"));
    let old_main = read("1-ora.conf")?;
    let old_log = read("2-boot-log.conf")?;
    let point = |s: &str| -> String {
        s.lines()
            .map(|l| {
                if l.starts_with("linux") {
                    format!("linux   /{new_kernel}")
                } else {
                    l.replace(old_uuid, new_uuid)
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    };
    let previous: String = old_main
        .lines()
        .map(|l| {
            if l.starts_with("title") {
                "title   ora (before the update)".to_string()
            } else if l.starts_with("sort-key") {
                "sort-key 3".to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let write = |n: &str, s: &str| -> Result<(), String> {
        let t = entries.join(format!("{n}.tmp"));
        let mut f = std::fs::File::create(&t).map_err(|e| e.to_string())?;
        f.write_all(s.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        std::fs::rename(&t, entries.join(n)).map_err(|e| e.to_string())
    };
    write("3-ora-previous.conf", &previous)?;
    write("2-boot-log.conf", &point(&old_log))?;
    write("1-ora.conf", &point(&old_main))?;
    unsafe { libc::sync() };
    report(total as u64);
    Ok(())
}

/// The block device (`mmcblk0p3`) of the GPT partition named `name`.
#[cfg(target_os = "linux")]
fn partition(name: &str) -> Option<String> {
    std::fs::read_dir("/sys/class/block")
        .ok()?
        .flatten()
        .find_map(|e| {
            let u = std::fs::read_to_string(e.path().join("uevent")).ok()?;
            u.lines()
                .any(|l| l == format!("PARTNAME={name}"))
                .then(|| e.file_name().to_string_lossy().into_owned())
        })
}

/// Off the handheld there is nothing to write: the download is acted out.
#[cfg(not(target_os = "linux"))]
fn install(m: &Manifest, phase: &Mutex<Phase>) -> Result<(), String> {
    let _ = (download, &m.system, &m.kernel, &m.dtbs);
    for i in 0..=40 {
        set(phase, Phase::Installing(m.build, i as f32 / 40.0));
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest() {
        let m = parse("build 57\ncommit abc\nsystem 10 AB\nkernel 5 cd\ndtbs 2 ef\n").unwrap();
        assert_eq!(m.build, 57);
        assert_eq!(m.system.size, 10);
        assert_eq!(m.system.sha, "ab");
        assert!(parse("build 1\n").is_none());
    }
}
