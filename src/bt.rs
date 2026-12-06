//! Bluetooth controllers and headphones, on a thread of its own: BlueZ through
//! `bluetoothctl`, one short command at a time.
//!
//! The thread keeps `State` current: which devices are paired, connected or nearby. While
//! the Bluetooth tab is open it scans, and lists every two seconds; otherwise it only checks
//! what is connected every few seconds, so sound can follow headphones (`State::audio`).
//! Pairings live in /var/lib/bluetooth, which the image points at /tmp; every change is
//! saved to `/ora/system/bluetooth.tar` (S40bluetoothd restores it at boot).

#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DevKind {
    Audio,
    Controller,
    #[default]
    Other,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dev {
    pub mac: String,
    pub name: String,
    pub kind: DevKind,
    pub paired: bool,
    pub connected: bool,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// BlueZ answers and there is an adapter.
    pub available: bool,
    pub on: bool,
    /// Connected first, then paired, then nearby.
    pub devices: Vec<Dev>,
    /// The device being paired or connected.
    pub busy: Option<String>,
    /// Connected headphones or speakers, for sound to go to.
    pub audio: Option<String>,
}

pub enum Cmd {
    Power(bool),
    /// Scans and lists often while the Bluetooth tab is open.
    Watch(bool),
    /// Pairs if needed, then connects.
    Connect(String),
    Disconnect(String),
    Forget(String),
}

pub struct Bt {
    tx: Sender<Cmd>,
    state: Arc<Mutex<State>>,
}

impl Bt {
    pub fn start(on: bool) -> Bt {
        let (tx, rx) = channel();
        let state = Arc::new(Mutex::new(State {
            on,
            ..State::default()
        }));
        let s = state.clone();
        std::thread::spawn(move || run(rx, s, on));
        Bt { tx, state }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    pub fn state(&self) -> State {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

/// One `bluetoothctl` command; its output, or None if it couldn't run.
/// bluetoothctl waits for bluetoothd for ever, so every command gets a deadline: longer
/// for pairing and connecting, which wait on the other device.
#[cfg(target_os = "linux")]
fn ctl(args: &[&str]) -> Option<String> {
    use std::io::Read;
    let slow = args.iter().any(|a| matches!(*a, "pair" | "connect"));
    let limit = Duration::from_secs(if slow { 45 } else { 6 });
    let mut child = std::process::Command::new("bluetoothctl")
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    // Read on the side, so a full pipe never stalls it.
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = stdout.read_to_end(&mut b);
        b
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                eprintln!("ora: bluetooth: bluetoothctl {} took too long", args.join(" "));
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = reader.join().ok()?;
    Some(strip(&String::from_utf8_lossy(&out)))
}

/// Takes out terminal colors and the prompt bluetoothctl prints.
fn strip(s: &str) -> String {
    let mut out = String::new();
    let mut esc = false;
    for c in s.chars() {
        match c {
            '\x1b' => esc = true,
            c if esc => {
                if c.is_ascii_alphabetic() {
                    esc = false;
                }
            }
            '\x01' | '\x02' | '\r' => {}
            c => out.push(c),
        }
    }
    out
}

/// "Device AA:BB:CC:DD:EE:FF Name" lines: (address, name). Event lines ("[NEW] Device …")
/// aren't part of the answer; a prompt before a line ("[bluetooth]# ") is.
fn device_lines(s: &str) -> Vec<(String, String)> {
    s.lines()
        .filter_map(|l| {
            let mut l = l.trim();
            if l.starts_with('[') {
                l = l.split_once("]# ")?.1;
            }
            let rest = l.strip_prefix("Device ")?;
            let (mac, name) = rest.split_once(' ').unwrap_or((rest, ""));
            (mac.len() == 17 && mac.chars().filter(|&c| c == ':').count() == 5)
                .then(|| (mac.to_string(), name.trim().to_string()))
        })
        .collect()
}

/// A device's kind from `info`: its icon, or the profiles it offers.
fn kind_of(info: &str) -> DevKind {
    for l in info.lines().map(str::trim) {
        if let Some(icon) = l.strip_prefix("Icon: ") {
            if icon.starts_with("audio") {
                return DevKind::Audio;
            }
            if icon == "input-gaming" {
                return DevKind::Controller;
            }
        }
    }
    if info.contains("Audio Sink") {
        DevKind::Audio
    } else if info.contains("Human Interface Device") {
        DevKind::Controller
    } else {
        DevKind::Other
    }
}

/// Unnamed devices show their address with dashes: not worth listing.
fn named(mac: &str, name: &str) -> bool {
    !name.is_empty() && name.replace('-', ":") != mac
}

#[cfg(target_os = "linux")]
fn save_pairings() {
    let _ = std::process::Command::new("sh")
        .args([
            "-c",
            "[ -d /ora/system ] && tar -cf /ora/system/bluetooth.tar.part -C /var/lib/bluetooth . \
             && mv /ora/system/bluetooth.tar.part /ora/system/bluetooth.tar && sync",
        ])
        .status();
}

#[cfg(target_os = "linux")]
fn run(rx: Receiver<Cmd>, state: Arc<Mutex<State>>, mut on: bool) {
    let set = |f: &mut dyn FnMut(&mut State)| {
        if let Ok(mut s) = state.lock() {
            f(&mut s)
        }
    };
    let mut kinds: HashMap<String, DevKind> = HashMap::new();
    let mut watching = false;
    let mut scan: Option<std::process::Child> = None;
    let mut last_list = Instant::now() - Duration::from_secs(60);
    let mut powered = None;
    loop {
        let wait = if watching { 2 } else { 4 };
        let cmd = match rx.recv_timeout(Duration::from_secs(wait)) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let adapter = std::path::Path::new("/sys/class/bluetooth/hci0").exists();
        match cmd {
            Some(Cmd::Power(p)) => {
                on = p;
                set(&mut |s| s.on = p);
            }
            Some(Cmd::Watch(w)) => watching = w,
            Some(Cmd::Connect(mac)) => {
                set(&mut |s| s.busy = Some(mac.clone()));
                let paired = ctl(&["info", &mac]).is_some_and(|i| i.contains("Paired: yes"));
                let mut ok = true;
                if !paired {
                    // Discovery slows pairing down; it starts again after.
                    if let Some(mut c) = scan.take() {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                    let out = ctl(&["--agent", "NoInputNoOutput", "--timeout", "30", "pair", &mac])
                        .unwrap_or_default();
                    eprintln!("ora: bluetooth: pair {mac}: {}", out.trim());
                    ok = out.contains("Pairing successful") || out.contains("AlreadyExists");
                    if ok {
                        ctl(&["trust", &mac]);
                    }
                }
                if ok {
                    let out = ctl(&["--timeout", "20", "connect", &mac]).unwrap_or_default();
                    eprintln!("ora: bluetooth: connect {mac}: {}", out.trim());
                }
                save_pairings();
                set(&mut |s| s.busy = None);
                last_list = Instant::now() - Duration::from_secs(60);
            }
            Some(Cmd::Disconnect(mac)) => {
                ctl(&["disconnect", &mac]);
                last_list = Instant::now() - Duration::from_secs(60);
            }
            Some(Cmd::Forget(mac)) => {
                ctl(&["remove", &mac]);
                save_pairings();
                last_list = Instant::now() - Duration::from_secs(60);
            }
            None => {}
        }
        if !adapter {
            set(&mut |s| {
                s.available = false;
                s.devices.clear();
                s.audio = None;
            });
            continue;
        }
        if powered != Some(on) {
            if on {
                let _ = std::process::Command::new("rfkill")
                    .args(["unblock", "bluetooth"])
                    .status();
            }
            ctl(&["power", if on { "on" } else { "off" }]);
            powered = Some(on);
        }
        // Scanning only while the tab is open (and Bluetooth is on).
        let scanning = scan.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)));
        if watching && on && !scanning && state.lock().map_or(true, |s| s.busy.is_none()) {
            scan = std::process::Command::new("bluetoothctl")
                .args(["--timeout", "120", "scan", "on"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok();
        } else if (!watching || !on) && scanning {
            if let Some(mut c) = scan.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        let every = if watching { 2 } else { 4 };
        if last_list.elapsed() < Duration::from_secs(every) {
            continue;
        }
        last_list = Instant::now();
        let Some(connected) = ctl(&["devices", "Connected"]) else {
            set(&mut |s| s.available = false);
            continue;
        };
        let connected = device_lines(&connected);
        let paired = device_lines(&ctl(&["devices", "Paired"]).unwrap_or_default());
        let nearby = if watching && on {
            device_lines(&ctl(&["devices"]).unwrap_or_default())
        } else {
            Vec::new()
        };
        let mut devices: Vec<Dev> = Vec::new();
        for (mac, name) in connected.iter().chain(&paired).chain(&nearby) {
            if devices.iter().any(|d| d.mac == *mac) || !named(mac, name) {
                continue;
            }
            let kind = *kinds
                .entry(mac.clone())
                .or_insert_with(|| kind_of(&ctl(&["info", mac]).unwrap_or_default()));
            devices.push(Dev {
                mac: mac.clone(),
                name: name.clone(),
                kind,
                paired: paired.iter().any(|p| p.0 == *mac),
                connected: connected.iter().any(|c| c.0 == *mac),
            });
        }
        let audio = devices
            .iter()
            .find(|d| d.connected && d.kind == DevKind::Audio)
            .map(|d| d.mac.clone());
        set(&mut |s| {
            s.available = true;
            s.devices = devices.clone();
            s.audio = audio.clone();
        });
    }
}

/// Pretend devices, for working on the interface.
#[cfg(not(target_os = "linux"))]
fn run(rx: Receiver<Cmd>, state: Arc<Mutex<State>>, on: bool) {
    let mk = |mac: &str, name: &str, kind, paired| Dev {
        mac: mac.into(),
        name: name.into(),
        kind,
        paired,
        connected: false,
    };
    let mut devs = vec![
        mk("AA:00:00:00:00:01", "Pro Controller", DevKind::Controller, true),
        mk("AA:00:00:00:00:02", "Studio Buds", DevKind::Audio, false),
        mk("AA:00:00:00:00:03", "8BitDo Ultimate", DevKind::Controller, false),
    ];
    let mut on = on;
    let mut watching = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(300)) {
            Ok(Cmd::Power(p)) => on = p,
            Ok(Cmd::Watch(w)) => watching = w,
            Ok(Cmd::Connect(mac)) => {
                if let Ok(mut s) = state.lock() {
                    s.busy = Some(mac.clone());
                }
                std::thread::sleep(Duration::from_millis(1500));
                for d in devs.iter_mut().filter(|d| d.mac == mac) {
                    d.paired = true;
                    d.connected = true;
                }
                if let Ok(mut s) = state.lock() {
                    s.busy = None;
                }
            }
            Ok(Cmd::Disconnect(mac)) => {
                for d in devs.iter_mut().filter(|d| d.mac == mac) {
                    d.connected = false;
                }
            }
            Ok(Cmd::Forget(mac)) => {
                for d in devs.iter_mut().filter(|d| d.mac == mac) {
                    d.connected = false;
                    d.paired = false;
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        let mut shown: Vec<Dev> = devs
            .iter()
            .filter(|d| on && (d.paired || watching))
            .cloned()
            .collect();
        shown.sort_by_key(|d| (!d.connected, !d.paired));
        if let Ok(mut s) = state.lock() {
            s.available = true;
            s.on = on;
            s.audio = shown
                .iter()
                .find(|d| d.connected && d.kind == DevKind::Audio)
                .map(|d| d.mac.clone());
            s.devices = shown;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bluetoothctl() {
        let out = "\x1b[0;94m[bluetooth]\x1b[0m# Device 98:B6:E9:12:34:56 Pro Controller\nDevice 11:22:33:44:55:66 11-22-33-44-55-66\n[NEW] Device 22:22:33:44:55:66 Speaker\n";
        let d = device_lines(&strip(out));
        assert_eq!(d.len(), 2);
        assert_eq!(d[0], ("98:B6:E9:12:34:56".to_string(), "Pro Controller".to_string()));
        assert!(!named(&d[1].0, &d[1].1));
        assert_eq!(kind_of("\tIcon: audio-headset\n"), DevKind::Audio);
        assert_eq!(kind_of("\tIcon: input-gaming\n"), DevKind::Controller);
        assert_eq!(kind_of("\tUUID: Audio Sink (0000110b-...)\n"), DevKind::Audio);
    }
}
