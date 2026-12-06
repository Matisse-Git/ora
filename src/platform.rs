//! The machine ora runs on: battery, screen brightness, power, storage and time. On the
//! handheld these are the kernel's files under /sys; on Windows they do nothing or are made
//! up, so the interface can be worked on.

use std::path::Path;

use std::sync::atomic::{AtomicI64, Ordering};

/// Where the machine's clock can't be set (Windows), the difference from it that the
/// clock shows, in seconds.
static SHIFT: AtomicI64 = AtomicI64::new(0);

/// The time now, in the time zone in use.
pub fn now() -> chrono::DateTime<chrono::Local> {
    chrono::Local::now() + chrono::Duration::seconds(SHIFT.load(Ordering::Relaxed))
}

/// The status bar's clock: "14:05", or "2:05 PM".
pub fn clock(h24: bool) -> String {
    now().format(if h24 { "%H:%M" } else { "%-I:%M %p" }).to_string()
}

/// The clock looks set: the year is one this build could be running in.
pub fn time_known() -> bool {
    use chrono::Datelike;
    chrono::Utc::now().year() >= 2026
}

/// Moves the clock by `delta` seconds (setting the time by hand), and remembers how far
/// the hardware clock is from it, so the time is right again after the next start.
pub fn adjust_time(delta: i64) {
    #[cfg(target_os = "linux")]
    {
        let t = chrono::Utc::now().timestamp() + delta;
        let ts = libc::timespec {
            tv_sec: t as libc::time_t,
            tv_nsec: 0,
        };
        if unsafe { libc::clock_settime(libc::CLOCK_REALTIME, &ts) } != 0 {
            eprintln!("ora: can't set the clock: {}", std::io::Error::last_os_error());
        }
        save_clock_offset();
    }
    #[cfg(not(target_os = "linux"))]
    {
        SHIFT.fetch_add(delta, Ordering::Relaxed);
    }
}

/// The hardware clock, in seconds. The RP5's keeps running while the handheld is off, but
/// it can't be set, so ora keeps how far it is from the real time (see S21clock).
fn rtc() -> Option<i64> {
    std::fs::read_to_string("/sys/class/rtc/rtc0/since_epoch")
        .ok()?
        .trim()
        .parse()
        .ok()
}

const CLOCK_OFFSET: &str = "/ora/system/clock-offset";

/// Writes how far the hardware clock is from the clock, when the clock looks set and the
/// difference moved (by more than 2 s, so it isn't written again and again).
pub fn save_clock_offset() {
    if !time_known() || !Path::new("/ora/system").is_dir() {
        return;
    }
    let Some(r) = rtc() else {
        return;
    };
    let off = chrono::Utc::now().timestamp() - r;
    let old: Option<i64> = std::fs::read_to_string(CLOCK_OFFSET)
        .ok()
        .and_then(|s| s.trim().parse().ok());
    if old.is_none_or(|o| (o - off).abs() > 2) {
        let _ = crate::retro::write_synced(Path::new(CLOCK_OFFSET), format!("{off}
").as_bytes());
    }
}

/// Asks a time server for the time, once, in the background (BusyBox ntpd).
pub fn sync_time() {
    #[cfg(target_os = "linux")]
    std::thread::spawn(|| {
        let ok = std::process::Command::new("ntpd")
            .args(["-n", "-q", "-p", "pool.ntp.org"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            eprintln!("ora: the clock is set from the internet");
            save_clock_offset();
        } else {
            eprintln!("ora: no answer from the time server");
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Battery {
    /// Percent, 0 to 100.
    pub level: u8,
    /// Plugged in and filling, or full on the charger.
    pub charging: bool,
}

/// The battery. On Windows there is no handheld battery, so it is made up.
pub fn battery() -> Battery {
    #[cfg(target_os = "linux")]
    {
        if let Ok(dir) = std::fs::read_dir("/sys/class/power_supply") {
            for e in dir.flatten() {
                let p = e.path();
                let read = |f: &str| std::fs::read_to_string(p.join(f)).unwrap_or_default();
                if read("type").trim() != "Battery" {
                    continue;
                }
                if let Ok(v) = read("capacity").trim().parse::<u8>() {
                    let status = read("status");
                    return Battery {
                        level: v.min(100),
                        charging: matches!(status.trim(), "Charging" | "Full"),
                    };
                }
            }
        }
    }
    Battery {
        level: 72,
        charging: false,
    }
}

/// The panel's brightness control: `/sys/class/backlight/<the first one>`.
fn backlight() -> Option<std::path::PathBuf> {
    std::fs::read_dir("/sys/class/backlight")
        .ok()?
        .flatten()
        .map(|e| e.path())
        .min()
}

/// Sets the screen to `pct` of full brightness. The curve is squared, as the eye sees it,
/// and 0 still shows a dim picture: only `screen_off` turns it black.
pub fn set_brightness(pct: u8) {
    let Some(bl) = backlight() else {
        return;
    };
    let Some(max) = std::fs::read_to_string(bl.join("max_brightness"))
        .ok()
        .and_then(|s| s.trim().parse::<f32>().ok())
    else {
        return;
    };
    let k = pct.min(100) as f32 / 100.0;
    let v = (max * (0.02 + 0.98 * k * k)).round().max(1.0);
    let _ = std::fs::write(bl.join("brightness"), format!("{}", v as u32));
}

pub fn screen_off() {
    if let Some(bl) = backlight() {
        let _ = std::fs::write(bl.join("brightness"), "0");
    }
}

/// Suspends the whole machine until the power button (or the charger) wakes it, and
/// returns then. Returns false at once where suspending isn't possible.
pub fn suspend() -> bool {
    if !Path::new("/sys/power/state").exists() {
        return false;
    }
    match std::fs::write("/sys/power/state", "mem") {
        Ok(()) => true,
        Err(e) => {
            eprintln!("ora: can't suspend: {e}");
            false
        }
    }
}

/// Turns the handheld off, or restarts it. Init stops everything first.
pub fn power_off(restart: bool) {
    let cmd = if restart { "/sbin/reboot" } else { "/sbin/poweroff" };
    if Path::new(cmd).exists() {
        let _ = std::process::Command::new(cmd).status();
    }
}

/// Free and total bytes of the file system holding `p`.
pub fn storage(p: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let c = CString::new(p.as_os_str().as_bytes()).ok()?;
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
            return None;
        }
        let unit = s.f_frsize as u64;
        Some((s.f_bavail as u64 * unit, s.f_blocks as u64 * unit))
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        None
    }
}

/// "38 GB free of 119 GB".
pub fn storage_text(p: &Path) -> String {
    match storage(p) {
        Some((free, total)) => format!("{} free of {}", size(free), size(total)),
        None => String::new(),
    }
}

/// Bytes as people say them: "820 MB", "38 GB", "1.2 TB".
pub fn size(b: u64) -> String {
    const GB: f64 = 1e9;
    let b = b as f64;
    if b < GB {
        format!("{} MB", (b / 1e6).round())
    } else if b < 1000.0 * GB {
        format!("{} GB", (b / GB).round())
    } else {
        format!("{:.1} TB", b / (1000.0 * GB))
    }
}

/// Uses time zone `tz` ("Asia/Tokyo") for the clock, and for the games ora runs.
pub fn set_time_zone(tz: &str) {
    std::env::set_var("TZ", tz);
    #[cfg(target_os = "linux")]
    if !Path::new("/usr/share/zoneinfo").join(tz).exists() {
        eprintln!("ora: there is no /usr/share/zoneinfo/{tz}");
    }
    // Windows doesn't read TZ: the clock is moved by the zone's offset instead, which is
    // enough to try the setting.
    #[cfg(windows)]
    {
        let off = WINDOWS_ZONES
            .iter()
            .find(|z| z.0 == tz)
            .map_or(0, |z| z.1);
        let here = chrono::Local::now().offset().local_minus_utc() as i64;
        SHIFT.store(off * 60 - here, Ordering::Relaxed);
    }
}

/// Standard offsets in minutes, for trying time zones on Windows.
#[cfg(windows)]
const WINDOWS_ZONES: &[(&str, i64)] = &[
    ("Asia/Tokyo", 540),
    ("Europe/London", 0),
    ("Europe/Paris", 60),
    ("Europe/Brussels", 60),
    ("Europe/Amsterdam", 60),
    ("America/New_York", -300),
    ("America/Los_Angeles", -480),
    ("Australia/Sydney", 600),
    ("Etc/UTC", 0),
];

/// Writes one line to the log with the time since boot, ora's memory (resident set) and the
/// CPU time it has used, for measuring boot time and idle cost. Off Linux it does nothing.
pub fn log_stats(what: &str) {
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
    let uptime = read("/proc/uptime");
    let Some(up) = uptime.split_whitespace().next() else {
        return;
    };
    let rss = read("/proc/self/status")
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:").map(|v| v.trim().to_string()))
        .unwrap_or_default();
    // utime and stime, fields 14 and 15, in clock ticks (100 a second on arm64); the
    // command name in field 2 can hold spaces, so count from after its ')'.
    let stat = read("/proc/self/stat");
    let ticks: u64 = stat
        .rsplit_once(')')
        .map(|(_, rest)| {
            rest.split_whitespace()
                .skip(11)
                .take(2)
                .filter_map(|v| v.parse::<u64>().ok())
                .sum()
        })
        .unwrap_or(0);
    eprintln!(
        "ora: {what} at {up} s, rss {rss}, cpu {:.1} s",
        ticks as f64 / 100.0
    );
}

/// The kernel's version, for About.
pub fn kernel() -> String {
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}
