//! What box art and gameplay clips share: a job on a background thread that says how far it
//! has got, the `.missing` list of games that had nothing (so they aren't asked about again
//! unless asked to), and the little JSON and URL helpers both lookups need.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    /// Files saved so far.
    pub got: usize,
    pub finished: bool,
    /// Why nothing could be fetched, if so.
    pub failed: Option<String>,
}

pub struct Job {
    p: Arc<Mutex<Progress>>,
}

impl Job {
    /// Runs `work` on a new thread for `total` games; it reports through the progress it is
    /// given.
    pub fn start(total: usize, work: impl FnOnce(&Mutex<Progress>) + Send + 'static) -> Job {
        let p = Arc::new(Mutex::new(Progress {
            total,
            ..Progress::default()
        }));
        let q = p.clone();
        std::thread::spawn(move || work(&q));
        Job { p }
    }

    pub fn state(&self) -> Progress {
        self.p.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// How far it has got, 0 to 1.
    pub fn fraction(&self) -> f32 {
        let p = self.state();
        if p.total > 0 {
            p.done as f32 / p.total as f32
        } else {
            0.0
        }
    }
}

/// Changes the progress from the job's thread.
pub fn report(p: &Mutex<Progress>, f: impl FnOnce(&mut Progress)) {
    f(&mut p.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The games in `<dir>/.missing`; none when asking about them `again`.
pub fn missing(dir: &Path, again: bool) -> HashSet<String> {
    if again {
        return HashSet::new();
    }
    std::fs::read_to_string(dir.join(".missing"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// Writes `<dir>/.missing`, sorted.
pub fn save_missing(dir: &Path, missing: &HashSet<String>) {
    let mut v: Vec<&String> = missing.iter().collect();
    v.sort();
    let text: String = v.iter().map(|s| format!("{s}\n")).collect();
    let _ = std::fs::write(dir.join(".missing"), text);
}

/// Every JSON string that follows `key` (as `key"…"`), unescaped.
pub fn strings_after(json: &str, key: &str) -> Vec<String> {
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
pub fn encode(s: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_json_and_encodes() {
        let t = r#"[{"path":"A \"B\" & C.png","sha":"1"}]"#;
        assert_eq!(strings_after(t, "\"path\":"), vec!["A \"B\" & C.png".to_string()]);
        assert_eq!(encode("Mario (USA).png"), "Mario%20%28USA%29.png");
    }

    #[test]
    fn keeps_the_missing_list() {
        let d = std::env::temp_dir().join("ora-missing-test");
        let _ = std::fs::create_dir_all(&d);
        let m: HashSet<String> = ["b".to_string(), "a".to_string()].into();
        save_missing(&d, &m);
        assert_eq!(std::fs::read_to_string(d.join(".missing")).unwrap(), "a\nb\n");
        assert_eq!(missing(&d, false), m);
        assert!(missing(&d, true).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
