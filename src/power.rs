//! Performance and fan profiles, through sysfs. Nothing here exists off the handheld, so
//! every write quietly does nothing there.
//!
//! Performance sets each CPU cluster's cpufreq governor and top speed, and the GPU's
//! devfreq governor. The fan stays under the kernel's thermal control (the devicetree binds
//! it to cluster1's active trip points); a fan profile moves those trip points up or down.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const PERFORMANCE: [&str; 3] = ["Battery saver", "Balanced", "Max"];
pub const FAN: [&str; 3] = ["Quiet", "Auto", "Cool"];

/// How far each fan profile moves the trip points, in millidegrees.
const FAN_SHIFT: [i64; 3] = [10_000, 0, -10_000];
/// Battery saver's top CPU speed, as a share of each cluster's highest.
const SAVER_TOP: u64 = 70;

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default().trim().to_string()
}

fn write(p: &Path, v: &str) {
    if let Err(e) = std::fs::write(p, v) {
        eprintln!("ora: can't write {v} to {}: {e}", p.display());
    }
}

fn dirs(parent: &str, prefix: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix))
        })
        .collect();
    v.sort();
    v
}

/// 0 battery saver, 1 balanced, 2 max.
pub fn set_performance(level: usize) {
    for policy in dirs("/sys/devices/system/cpu/cpufreq", "policy") {
        let govs = read(&policy.join("scaling_available_governors"));
        let has = |g: &str| govs.split_whitespace().any(|x| x == g);
        let gov = match level {
            2 if has("performance") => "performance",
            _ if has("schedutil") => "schedutil",
            _ if has("ondemand") => "ondemand",
            _ => continue,
        };
        let top: u64 = read(&policy.join("cpuinfo_max_freq")).parse().unwrap_or(0);
        if top == 0 {
            continue;
        }
        let max = if level == 0 {
            // The fastest listed speed within the cap, or the cap itself.
            let cap = top * SAVER_TOP / 100;
            read(&policy.join("scaling_available_frequencies"))
                .split_whitespace()
                .filter_map(|f| f.parse::<u64>().ok())
                .filter(|&f| f <= cap)
                .max()
                .unwrap_or(cap)
        } else {
            top
        };
        write(&policy.join("scaling_governor"), gov);
        write(&policy.join("scaling_max_freq"), &max.to_string());
    }
    // The GPU (devfreq names it after its node, e.g. 3d00000.gpu).
    for dev in dirs("/sys/class/devfreq", "") {
        if !dev.to_string_lossy().contains("gpu") {
            continue;
        }
        let govs = read(&dev.join("available_governors"));
        let gov = if level == 2 { "performance" } else { "simple_ondemand" };
        if govs.split_whitespace().any(|g| g == gov) {
            write(&dev.join("governor"), gov);
        }
    }
}

/// Every active trip point and its temperature at boot, before any profile moved it.
fn active_trips() -> &'static [(PathBuf, i64)] {
    static TRIPS: OnceLock<Vec<(PathBuf, i64)>> = OnceLock::new();
    TRIPS.get_or_init(|| {
        let mut out = Vec::new();
        for zone in dirs("/sys/class/thermal", "thermal_zone") {
            for k in 0.. {
                let ty = zone.join(format!("trip_point_{k}_type"));
                if !ty.exists() {
                    break;
                }
                if read(&ty) != "active" {
                    continue;
                }
                let t = zone.join(format!("trip_point_{k}_temp"));
                if let Ok(v) = read(&t).parse::<i64>() {
                    out.push((t, v));
                }
            }
        }
        out
    })
}

/// 0 quiet, 1 auto, 2 cool.
pub fn set_fan(profile: usize) {
    let shift = FAN_SHIFT[profile.min(2)];
    for (path, base) in active_trips() {
        write(path, &(base + shift).to_string());
    }
}
