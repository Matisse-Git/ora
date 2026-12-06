//! The machine ora runs on: battery, screen brightness, power, storage and time. On the
//! handheld these are the kernel's files under /sys; on Windows they do nothing or are made
//! up, so the interface can be worked on.

use std::path::Path;

pub fn clock() -> String {
    chrono::Local::now().format("%H:%M").to_string()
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
}

/// The kernel's version, for About.
pub fn kernel() -> String {
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}
