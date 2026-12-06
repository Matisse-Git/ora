//! Adding games over Wi-Fi: while the Add games sheet is open, ora serves a small web page
//! (port 80, or 8080 where 80 is taken). A phone or PC on the same network opens it, picks
//! files, and each one is sent with a PUT into the console's games folder (or BIOS files).
//!
//! Files arrive as `.<name>.part` and are renamed when complete, so a half-sent game is
//! never scanned. The server stops when the sheet closes.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PAGE: &str = include_str!("share.html");

/// What the sheet shows.
#[derive(Clone, Default, Debug)]
pub struct Progress {
    /// The file being received: its name, bytes so far, and its size.
    pub current: Option<(String, u64, u64)>,
    /// Files received whole.
    pub done: u32,
    /// Files that stopped part way.
    pub failed: u32,
}

/// A place files can be sent to: the folder name used in the page, what it's called, and
/// where it is.
#[derive(Clone)]
pub struct Target {
    pub id: String,
    pub name: String,
    pub dir: PathBuf,
}

pub struct Share {
    pub port: u16,
    progress: Arc<Mutex<Progress>>,
    stop: Arc<AtomicBool>,
}

impl Share {
    pub fn start(targets: Vec<Target>) -> std::io::Result<Share> {
        let (listener, port) = match TcpListener::bind("0.0.0.0:80") {
            Ok(l) => (l, 80),
            Err(_) => (TcpListener::bind("0.0.0.0:8080")?, 8080),
        };
        listener.set_nonblocking(true)?;
        // What a sender that stopped part way left behind last time.
        for t in &targets {
            for e in std::fs::read_dir(&t.dir).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with('.') && n.ends_with(".part") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let progress = Arc::new(Mutex::new(Progress::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (p, s) = (progress.clone(), stop.clone());
        let targets = Arc::new(targets);
        std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (p, t) = (p.clone(), targets.clone());
                        std::thread::spawn(move || {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
                            if let Err(e) = serve(stream, &t, &p) {
                                eprintln!("ora: add games: {e}");
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
        });
        eprintln!("ora: add games: serving on port {port}");
        Ok(Share {
            port,
            progress,
            stop,
        })
    }

    pub fn progress(&self) -> Progress {
        self.progress.lock().map(|p| p.clone()).unwrap_or_default()
    }

    /// The address to type, or to put in the QR code.
    pub fn url(&self, ip: &str) -> String {
        if self.port == 80 {
            format!("http://{ip}")
        } else {
            format!("http://{ip}:{}", self.port)
        }
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn serve(stream: TcpStream, targets: &[Target], progress: &Mutex<Progress>) -> std::io::Result<()> {
    let mut r = BufReader::new(stream.try_clone()?);
    let mut w = stream;
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let mut length: Option<u64> = None;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                length = v.trim().parse().ok();
            }
        }
    }
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    match (method.as_str(), path) {
        ("GET", "/") => {
            let opts: String = targets
                .iter()
                .map(|t| format!("<option value=\"{}\">{}</option>", t.id, html(&t.name)))
                .collect();
            let body = PAGE.replace("{{TARGETS}}", &opts);
            reply(
                &mut w,
                "200 OK",
                "text/html; charset=utf-8",
                body.as_bytes(),
            )
        }
        ("PUT", "/upload") => {
            let q = |k: &str| {
                query
                    .split('&')
                    .find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
                    .map(unescape)
            };
            let (Some(to), Some(name), Some(len)) = (q("to"), q("name"), length) else {
                return reply(&mut w, "400 Bad Request", "text/plain", b"bad request");
            };
            let Some(t) = targets.iter().find(|t| t.id == to) else {
                return reply(&mut w, "400 Bad Request", "text/plain", b"no such console");
            };
            let Some(name) = safe_name(&name) else {
                return reply(&mut w, "400 Bad Request", "text/plain", b"bad file name");
            };
            match receive(&mut r, &t.dir, &name, len, progress) {
                Ok(()) => reply(&mut w, "200 OK", "text/plain", b"ok"),
                Err(e) => {
                    eprintln!("ora: add games: {name}: {e}");
                    reply(&mut w, "500 Internal Server Error", "text/plain", b"failed")
                }
            }
        }
        _ => reply(&mut w, "404 Not Found", "text/plain", b"not found"),
    }
}

fn receive(
    r: &mut impl Read,
    dir: &Path,
    name: &str,
    len: u64,
    progress: &Mutex<Progress>,
) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let part = dir.join(format!(".{name}.part"));
    let set = |f: &mut dyn FnMut(&mut Progress)| {
        if let Ok(mut p) = progress.lock() {
            f(&mut p)
        }
    };
    set(&mut |p| p.current = Some((name.to_string(), 0, len)));
    let result = (|| {
        let mut f = std::fs::File::create(&part)?;
        let mut buf = vec![0u8; 256 * 1024];
        let mut got = 0u64;
        while got < len {
            let want = buf.len().min((len - got) as usize);
            let n = r.read(&mut buf[..want])?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "the sender stopped",
                ));
            }
            f.write_all(&buf[..n])?;
            got += n as u64;
            set(&mut |p| {
                if let Some(c) = &mut p.current {
                    c.1 = got;
                }
            });
        }
        f.sync_all()?;
        std::fs::rename(&part, dir.join(name))
    })();
    set(&mut |p| {
        p.current = None;
        if result.is_ok() {
            p.done += 1;
        } else {
            p.failed += 1;
        }
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn reply(w: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        w,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    w.write_all(body)?;
    w.flush()
}

/// A file name that stays in its folder: no folders, no hidden files.
fn safe_name(name: &str) -> Option<String> {
    let n = name.trim();
    let bad =
        n.is_empty() || n.starts_with('.') || n.contains(['/', '\\', ':', '\0']) || n.len() > 240;
    (!bad).then(|| n.to_string())
}

/// Undoes the page's encodeURIComponent (which leaves no `+` for a space).
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(v) => {
                        out.push(v);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(
            unescape("Super%20Mario%20World.sfc"),
            "Super Mario World.sfc"
        );
        assert_eq!(unescape("a%2"), "a%2");
        assert!(safe_name("../x").is_none());
        assert!(safe_name(".hidden").is_none());
        assert_eq!(
            safe_name("Zelda (USA).gba").as_deref(),
            Some("Zelda (USA).gba")
        );
    }
}
