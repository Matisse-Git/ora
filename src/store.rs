//! What ora remembers between runs, as plain text a person can read: `ora.conf` holds the
//! settings (`key = value` lines), `library.txt` the favorites and play time of each game.
//! On the handheld they live in `/ora/system`, on the card's ORA partition.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Conf {
    path: Option<PathBuf>,
    pub map: BTreeMap<String, String>,
}

impl Conf {
    /// Reads `<dir>/ora.conf`. With no folder, settings last until ora stops.
    pub fn load(dir: Option<&Path>) -> Conf {
        let path = dir.map(|d| d.join("ora.conf"));
        let mut map = BTreeMap::new();
        if let Some(text) = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
            for line in text.lines() {
                let line = line.trim();
                if line.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = line.split_once('=') {
                    map.insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
        Conf { path, map }
    }

    pub fn get(&self, k: &str) -> Option<&str> {
        self.map.get(k).map(String::as_str)
    }

    pub fn num(&self, k: &str, default: u8) -> u8 {
        self.get(k).and_then(|v| v.parse().ok()).unwrap_or(default)
    }

    pub fn flag(&self, k: &str, default: bool) -> bool {
        match self.get(k) {
            Some("on") => true,
            Some("off") => false,
            _ => default,
        }
    }

    pub fn set(&mut self, k: &str, v: impl ToString) {
        self.map.insert(k.to_string(), v.to_string());
    }

    pub fn set_flag(&mut self, k: &str, on: bool) {
        self.set(k, if on { "on" } else { "off" });
    }

    pub fn save(&self) {
        let Some(p) = &self.path else {
            return;
        };
        let mut s = String::from("# ora's settings. ora rewrites this file when they change.\n");
        for (k, v) in &self.map {
            s.push_str(&format!("{k} = {v}\n"));
        }
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Err(e) = crate::retro::write_synced(p, s.as_bytes()) {
            eprintln!("ora: can't save settings: {e}");
        }
    }
}

/// One game's line in `library.txt`: `<console id>/<file name>`, then what ora knows.
#[derive(Default, Clone, Copy)]
pub struct GameData {
    pub fav: bool,
    pub minutes: u32,
}

pub fn load_library(p: &Path) -> BTreeMap<String, GameData> {
    let mut out = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(p) else {
        return out;
    };
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        let mut f = line.split('\t');
        let (Some(key), Some(fav), Some(min)) = (f.next(), f.next(), f.next()) else {
            continue;
        };
        out.insert(
            key.to_string(),
            GameData {
                fav: fav == "fav",
                minutes: min.parse().unwrap_or(0),
            },
        );
    }
    out
}

pub fn save_library(p: &Path, games: &BTreeMap<String, GameData>) {
    let mut s = String::from("# game\tfav or -\tminutes played\n");
    for (k, d) in games {
        if d.fav || d.minutes > 0 {
            let fav = if d.fav { "fav" } else { "-" };
            s.push_str(&format!("{k}\t{fav}\t{}\n", d.minutes));
        }
    }
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Err(e) = crate::retro::write_synced(p, s.as_bytes()) {
        eprintln!("ora: can't save the library: {e}");
    }
}
