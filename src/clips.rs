//! Gameplay clips from ScreenScraper (screenscraper.fr), on a background thread.
//!
//! ScreenScraper wants a developer id for the program and, for a decent daily quota, a
//! member account. Both come from `screenscraper.txt` beside the library's other settings
//! (`/ora/system` on the handheld), which ora writes empty for the owner to fill in; nothing
//! is fetched until it has a developer id. Each game is looked up by its file name, size and
//! (for files up to 64 MB) CRC, and its "normalized" clip is saved to
//! `<videos>/<console id>/<game file name>.mp4`. Games without a clip are remembered in
//! `.missing`, as with box art.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::boxart::{encode, strings_after, Progress};

const API: &str = "https://api.screenscraper.fr/api2/jeuInfos.php";
const SOFT: &str = "ora";
const ACCOUNT_FILE: &str = "screenscraper.txt";
const TEMPLATE: &str = "# ScreenScraper, for gameplay videos: https://www.screenscraper.fr\n\
# devid and devpassword are a developer account's; user and password your own.\n\
devid=\n\
devpassword=\n\
user=\n\
password=\n";

/// ScreenScraper's system number for a console id.
fn system_id(console: &str) -> Option<u32> {
    Some(match console {
        "genesis" => 1,
        "nes" => 3,
        "snes" => 4,
        "gb" => 9,
        "gbc" => 10,
        "gba" => 12,
        "n64" => 14,
        "ps1" => 57,
        _ => return None,
    })
}

#[derive(Clone, Default)]
pub struct Account {
    pub devid: String,
    pub devpassword: String,
    pub user: String,
    pub password: String,
}

impl Account {
    /// The account in `<system>/screenscraper.txt`, if it has a developer id. Writes the
    /// file empty, to be filled in, when there is none.
    pub fn load(system: &Path) -> Option<Account> {
        let file = system.join(ACCOUNT_FILE);
        let Ok(text) = std::fs::read_to_string(&file) else {
            if system.is_dir() {
                let _ = std::fs::write(&file, TEMPLATE);
            }
            return None;
        };
        let a = parse(&text);
        (!a.devid.is_empty() && !a.devpassword.is_empty()).then_some(a)
    }

    /// Whatever `<system>/screenscraper.txt` holds, set up or not.
    pub fn read(system: &Path) -> Account {
        std::fs::read_to_string(system.join(ACCOUNT_FILE))
            .map(|t| parse(&t))
            .unwrap_or_default()
    }

    /// Writes the account to `<system>/screenscraper.txt`.
    pub fn save(&self, system: &Path) -> std::io::Result<()> {
        let _ = std::fs::create_dir_all(system);
        let head: String = TEMPLATE.lines().filter(|l| l.starts_with('#')).map(|l| format!("{l}\n")).collect();
        let text = format!(
            "{head}devid={}\ndevpassword={}\nuser={}\npassword={}\n",
            self.devid, self.devpassword, self.user, self.password
        );
        std::fs::write(system.join(ACCOUNT_FILE), text)
    }

    fn query(&self) -> String {
        let mut q = format!(
            "devid={}&devpassword={}&softname={SOFT}&output=json",
            encode(&self.devid),
            encode(&self.devpassword)
        );
        if !self.user.is_empty() {
            q += &format!("&ssid={}&sspassword={}", encode(&self.user), encode(&self.password));
        }
        q
    }
}

fn parse(text: &str) -> Account {
    let mut a = Account::default();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once(['=', ':']) else {
            continue;
        };
        let v = v.trim().to_string();
        match k.trim().to_ascii_lowercase().as_str() {
            "devid" => a.devid = v,
            "devpassword" => a.devpassword = v,
            "user" | "ssid" => a.user = v,
            "password" | "sspassword" => a.password = v,
            _ => {}
        }
    }
    a
}

/// A game without a clip yet.
pub struct Wanted {
    pub console: &'static str,
    pub rom: PathBuf,
    /// Where its clip goes.
    pub dest: PathBuf,
}

pub struct Fetcher {
    p: Arc<Mutex<Progress>>,
}

impl Fetcher {
    /// Starts fetching. `again` also asks about games that had no clip last time.
    pub fn start(account: Account, wanted: Vec<Wanted>, again: bool) -> Fetcher {
        let p = Arc::new(Mutex::new(Progress {
            total: wanted.len(),
            ..Progress::default()
        }));
        let q = p.clone();
        std::thread::spawn(move || run(&account, wanted, again, &q));
        Fetcher { p }
    }

    /// Games done so far, of how many; clips saved; whether it has finished; why nothing
    /// could be fetched, if so.
    pub fn state(&self) -> (usize, usize, usize, bool, Option<String>) {
        let p = self.p.lock().unwrap_or_else(|e| e.into_inner());
        (p.done, p.total, p.got, p.finished, p.failed.clone())
    }
}

/// Why a lookup failed: worth going on with the next game, or not.
enum Failed {
    Skip(String),
    Stop(String),
}

fn run(account: &Account, wanted: Vec<Wanted>, again: bool, p: &Mutex<Progress>) {
    let set = |f: &dyn Fn(&mut Progress)| f(&mut p.lock().unwrap_or_else(|e| e.into_inner()));
    let mut got = 0;
    let mut error = None;
    let mut consoles: Vec<&'static str> = wanted.iter().map(|w| w.console).collect();
    consoles.dedup();
    'all: for console in consoles {
        let games: Vec<&Wanted> = wanted.iter().filter(|w| w.console == console).collect();
        let (Some(dir), Some(sys)) = (games[0].dest.parent(), system_id(console)) else {
            set(&|p| p.done += games.len());
            continue;
        };
        let _ = std::fs::create_dir_all(dir);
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
        for w in games {
            let name = w.rom.file_name().map(|n| n.to_string_lossy().into_owned());
            let name = name.unwrap_or_default();
            if !missing.contains(&name) {
                match lookup(account, sys, &w.rom).and_then(|u| match u {
                    Some(url) => download(&url, &w.dest).map(Some),
                    None => Ok(None),
                }) {
                    Ok(Some(())) => {
                        got += 1;
                        set(&|p| p.got += 1);
                    }
                    Ok(None) => {
                        missing.insert(name.clone());
                    }
                    Err(Failed::Skip(e)) => {
                        eprintln!("ora: clips: {name}: {e}");
                        error = Some(e);
                    }
                    Err(Failed::Stop(e)) => {
                        eprintln!("ora: clips: stopping: {e}");
                        error = Some(e);
                        save_missing(&missing_file, &missing);
                        break 'all;
                    }
                }
                // ScreenScraper asks for a gentle pace.
                std::thread::sleep(Duration::from_millis(1200));
            }
            set(&|p| p.done += 1);
        }
        save_missing(&missing_file, &missing);
    }
    eprintln!("ora: clips: {got} found");
    set(&|p| {
        p.done = p.total;
        p.finished = true;
        if got == 0 {
            p.failed = error.clone();
        }
    });
}

fn save_missing(file: &Path, missing: &HashSet<String>) {
    let mut v: Vec<&String> = missing.iter().collect();
    v.sort();
    let text: String = v.iter().map(|s| format!("{s}\n")).collect();
    let _ = std::fs::write(file, text);
}

/// The game's clip address, or None if ScreenScraper has no clip (or no such game).
fn lookup(account: &Account, sys: u32, rom: &Path) -> Result<Option<String>, Failed> {
    let name = rom.file_name().unwrap_or_default().to_string_lossy();
    let size = std::fs::metadata(rom).map(|m| m.len()).unwrap_or(0);
    let mut url = format!(
        "{API}?{}&systemeid={sys}&romtype=rom&romnom={}&romtaille={size}",
        account.query(),
        encode(&name)
    );
    let packed = rom
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip") || e.eq_ignore_ascii_case("7z"));
    if !packed && size <= 64 << 20 {
        if let Some(crc) = crc32_file(rom) {
            url += &format!("&crc={crc:08X}");
        }
    }
    let out = crate::update::curl(&url)
        .args(["--max-time", "40", "-A", SOFT])
        .output()
        .map_err(|e| Failed::Stop(format!("curl: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return match http_code(&err) {
            Some(404) => Ok(None),
            // Bad account, API closed, quota used up, too many threads or misses today.
            Some(401 | 403 | 423 | 426 | 429 | 430 | 431) => Err(Failed::Stop(err)),
            _ => Err(Failed::Skip(err)),
        };
    }
    Ok(clip_url(&String::from_utf8_lossy(&out.stdout)))
}

/// The HTTP status in curl's "The requested URL returned error: 404".
fn http_code(err: &str) -> Option<u16> {
    let at = err.find("error: ")? + 7;
    err[at..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// The normalized clip's address among a game's media, or else any clip's.
fn clip_url(json: &str) -> Option<String> {
    let medias = &json[json.find("\"medias\"")?..];
    let mut any = None;
    // Each medium is a flat object: no braces inside.
    for obj in medias.split('}') {
        let Some(start) = obj.rfind('{') else {
            continue;
        };
        let obj = &obj[start..];
        let kind = strings_after(obj, "\"type\":").into_iter().next();
        let url = strings_after(obj, "\"url\":").into_iter().next();
        match (kind.as_deref(), url) {
            (Some("video-normalized"), Some(u)) => return Some(u),
            (Some("video"), Some(u)) => any = any.or(Some(u)),
            _ => {}
        }
    }
    any
}

fn download(url: &str, dest: &Path) -> Result<(), Failed> {
    let part = dest.with_extension("mp4.part");
    let out = crate::update::curl(url)
        .args(["--max-time", "300", "-A", SOFT, "-o"])
        .arg(&part)
        .output()
        .map_err(|e| Failed::Stop(format!("curl: {e}")))?;
    let mut head = [0u8; 8];
    let is_mp4 = std::fs::File::open(&part)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && &head[4..8] == b"ftyp";
    if !out.status.success() || !is_mp4 {
        let _ = std::fs::remove_file(&part);
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(Failed::Skip(if err.is_empty() { "not a video".into() } else { err }));
    }
    std::fs::rename(&part, dest).map_err(|e| Failed::Skip(e.to_string()))
}

fn crc32_file(p: &Path) -> Option<u32> {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut f = std::fs::File::open(p).ok()?;
    let mut buf = vec![0u8; 1 << 16];
    let mut crc = !0u32;
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
        }
    }
    Some(!crc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_account() {
        let a = parse("# x\ndevid = me\ndevpassword=p=w\nuser: you\npassword=\n");
        assert_eq!(a.devid, "me");
        assert_eq!(a.devpassword, "p=w");
        assert_eq!(a.user, "you");
        assert_eq!(a.password, "");
        assert!(parse(TEMPLATE).devid.is_empty());
    }

    #[test]
    fn saves_the_account() {
        let d = std::env::temp_dir().join("ora-ss-test");
        let a = Account {
            devid: "id".into(),
            devpassword: "dp".into(),
            user: "me".into(),
            password: "p#=x".into(),
        };
        a.save(&d).unwrap();
        let b = Account::read(&d);
        assert_eq!((b.devid, b.devpassword, b.user, b.password), ("id".into(), "dp".into(), "me".into(), "p#=x".into()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn picks_the_normalized_clip() {
        let json = r#"{"response":{"jeu":{"noms":[{"text":"X"}],"medias":[
            {"type":"ss","parent":"jeu","url":"https:\/\/a\/ss.png","format":"png"},
            {"type":"video","parent":"jeu","url":"https:\/\/a\/v.mp4","format":"mp4"},
            {"type":"video-normalized","parent":"jeu","url":"https:\/\/a\/n.mp4","format":"mp4"}]}}}"#;
        assert_eq!(clip_url(json).as_deref(), Some("https://a/n.mp4"));
        let only = r#"{"medias":[{"type": "video", "url": "https:\/\/a\/v.mp4"}]}"#;
        assert_eq!(clip_url(only).as_deref(), Some("https://a/v.mp4"));
        assert_eq!(clip_url(r#"{"medias":[]}"#), None);
    }

    #[test]
    fn reads_curl_errors() {
        assert_eq!(http_code("curl: (22) The requested URL returned error: 430"), Some(430));
        assert_eq!(http_code("curl: (6) Could not resolve host"), None);
    }

    #[test]
    fn crc_matches() {
        let d = std::env::temp_dir().join("ora-crc-test");
        std::fs::write(&d, b"123456789").unwrap();
        assert_eq!(crc32_file(&d), Some(0xCBF4_3926));
        let _ = std::fs::remove_file(&d);
    }
}
