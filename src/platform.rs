//! What the UI needs to know about the machine it runs on.

pub fn clock() -> String {
    chrono::Local::now().format("%H:%M").to_string()
}

/// Battery charge in percent. On Windows there is no handheld battery, so it is made up.
pub fn battery() -> u8 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(dir) = std::fs::read_dir("/sys/class/power_supply") {
            for e in dir.flatten() {
                let p = e.path();
                let kind = std::fs::read_to_string(p.join("type")).unwrap_or_default();
                if kind.trim() == "Battery" {
                    if let Ok(c) = std::fs::read_to_string(p.join("capacity")) {
                        if let Ok(v) = c.trim().parse::<u8>() {
                            return v.min(100);
                        }
                    }
                }
            }
        }
    }
    72
}

pub fn wifi_connected() -> bool {
    true
}
