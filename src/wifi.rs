//! Wi-Fi, through wpa_supplicant's control socket (`/var/run/wpa_supplicant/<interface>`), on a
//! thread of its own so the interface never waits on it. The interface reads a copy of the
//! state and sends commands. The radio is switched with rfkill, which wpa_supplicant
//! follows. On Windows a pretend backend lists a few networks; any password of eight or
//! more characters joins.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Net {
    pub ssid: String,
    /// Signal in dBm: -50 is strong, -80 weak.
    pub signal: i32,
    pub secure: bool,
    /// Joined before, so it joins without a password.
    pub saved: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    WrongPassword,
    NoAnswer,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// wpa_supplicant is running: there is Wi-Fi hardware and it started.
    pub available: bool,
    /// No Wi-Fi hardware turned up, even after loading its driver.
    pub missing: bool,
    pub on: bool,
    /// Networks in range, strongest first. Each name once.
    pub nets: Vec<Net>,
    pub connected: Option<String>,
    pub ip: Option<String>,
    /// Joining this network right now.
    pub joining: Option<String>,
    /// The last join that didn't work, and why.
    pub failed: Option<(String, Failed)>,
}

pub enum Cmd {
    Scan,
    /// Join a network: with a password, without (open, or saved), as the network needs.
    Join { ssid: String, psk: Option<String> },
    Forget(String),
    Power(bool),
    /// The country the radio is in (ISO 3166, "JP"), for the channels it may use.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Country(String),
}

pub struct Wifi {
    tx: Sender<Cmd>,
    state: Arc<Mutex<State>>,
}

impl Wifi {
    pub fn start(on: bool) -> Wifi {
        let (tx, rx) = mpsc::channel();
        let state = Arc::new(Mutex::new(State {
            on,
            ..Default::default()
        }));
        let s = state.clone();
        std::thread::Builder::new()
            .name("wifi".into())
            .spawn(move || run(rx, s, on))
            .expect("the Wi-Fi thread");
        Wifi { tx, state }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    pub fn state(&self) -> State {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

#[cfg(target_os = "linux")]
fn run(rx: Receiver<Cmd>, state: Arc<Mutex<State>>, on: bool) {
    linux::run(rx, state, on)
}

#[cfg(not(target_os = "linux"))]
fn run(rx: Receiver<Cmd>, state: Arc<Mutex<State>>, on: bool) {
    // Pretend networks, for working on the interface.
    let mk = |ssid: &str, signal, secure| Net {
        ssid: ssid.to_string(),
        signal,
        secure,
        saved: false,
    };
    let all = vec![
        mk("Lantern 5G", -48, true),
        mk("Lantern", -55, true),
        mk("Harbor Guest", -67, false),
        mk("Kestrel", -78, true),
    ];
    let set = |f: &dyn Fn(&mut State)| {
        if let Ok(mut s) = state.lock() {
            f(&mut s)
        }
    };
    set(&|s| {
        s.available = true;
        s.on = on;
        // ORA_ONLINE starts joined, for trying what needs the internet.
        if on && std::env::var("ORA_ONLINE").is_ok() {
            s.connected = Some("Lantern 5G".to_string());
            s.ip = Some("192.168.1.20".to_string());
        }
    });
    let mut pending: Option<(String, bool, Instant)> = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Cmd::Scan) => set(&|s| {
                if s.on {
                    s.nets = all.clone();
                }
            }),
            Ok(Cmd::Join { ssid, psk }) => {
                let secure = all.iter().any(|n| n.ssid == ssid && n.secure);
                let ok = !secure || psk.as_ref().is_some_and(|p| p.chars().count() >= 8);
                set(&|s| {
                    s.joining = Some(ssid.clone());
                    s.failed = None;
                });
                pending = Some((ssid, ok, Instant::now()));
            }
            Ok(Cmd::Country(_)) => {}
            Ok(Cmd::Forget(ssid)) => set(&|s| {
                if s.connected.as_deref() == Some(&ssid) {
                    s.connected = None;
                    s.ip = None;
                }
            }),
            Ok(Cmd::Power(on)) => set(&|s| {
                s.on = on;
                if !on {
                    s.nets.clear();
                    s.connected = None;
                    s.ip = None;
                } else {
                    s.nets = all.clone();
                }
            }),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        if let Some((ssid, ok, at)) = pending.clone() {
            if at.elapsed() > Duration::from_millis(1200) {
                pending = None;
                set(&|s| {
                    s.joining = None;
                    if ok {
                        s.connected = Some(ssid.clone());
                        s.ip = Some("192.168.1.24".into());
                    } else {
                        s.failed = Some((ssid.clone(), Failed::WrongPassword));
                    }
                });
            }
        }
    }
}

/// Signal strength as 1 to 3 bars.
pub fn bars(dbm: i32) -> u8 {
    match dbm {
        d if d >= -60 => 3,
        d if d >= -72 => 2,
        _ => 1,
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::os::unix::net::UnixDatagram;
    use std::path::PathBuf;

    /// The Wi-Fi interface: the network interface with a `wireless` folder (wlan0 unless
    /// udev renamed it, as it did to wlp1s0).
    pub fn iface() -> Option<String> {
        let mut names: Vec<String> = std::fs::read_dir("/sys/class/net")
            .ok()?
            .flatten()
            .filter(|e| e.path().join("wireless").exists() || e.path().join("phy80211").exists())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names.into_iter().next()
    }

    fn ctrl_path(iface: &str) -> String {
        format!("/var/run/wpa_supplicant/{iface}")
    }
    const CONF: &str = "/ora/system/wpa_supplicant.conf";

    /// A process called `name` is running.
    fn running(name: &str) -> bool {
        std::fs::read_dir("/proc").is_ok_and(|d| {
            d.flatten().any(|e| {
                std::fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim() == name)
            })
        })
    }

    fn sh(cmd: &str, args: &[&str]) -> bool {
        match std::process::Command::new(cmd).args(args).output() {
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                if !err.trim().is_empty() {
                    eprintln!("ora: Wi-Fi: {cmd}: {}", err.trim());
                }
                o.status.success()
            }
            Err(e) => {
                eprintln!("ora: Wi-Fi: can't run {cmd}: {e}");
                false
            }
        }
    }

    /// Brings Wi-Fi up when the boot script (S41wifi) didn't: loads the driver, waits for
    /// the interface, then starts wpa_supplicant and udhcpc. Each step is logged once.
    pub struct Bring {
        since: Instant,
        modprobed: bool,
        last_start: Option<Instant>,
        said: String,
    }

    impl Bring {
        pub fn new() -> Bring {
            Bring {
                since: Instant::now(),
                modprobed: false,
                last_start: None,
                said: String::new(),
            }
        }

        fn say(&mut self, s: &str) {
            if self.said != s {
                eprintln!("ora: Wi-Fi: {s}");
                self.said = s.to_string();
            }
        }

        /// Returns true when the hardware hasn't turned up after 40 s.
        pub fn step(&mut self) -> bool {
            let Some(dev) = iface() else {
                if !self.modprobed && self.since.elapsed() > Duration::from_secs(8) {
                    self.modprobed = true;
                    self.say("no Wi-Fi interface yet, loading ath11k_pci");
                    sh("modprobe", &["ath11k_pci"]);
                }
                if self.since.elapsed() > Duration::from_secs(40) {
                    self.say("no Wi-Fi interface after 40 s: no Wi-Fi hardware, or its firmware didn't load");
                    return true;
                }
                return false;
            };
            let dev = dev.as_str();
            if std::path::Path::new(&ctrl_path(dev)).exists() {
                self.say("wpa_supplicant's socket is there, connecting");
                return false;
            }
            let recent = self
                .last_start
                .is_some_and(|t| t.elapsed() < Duration::from_secs(10));
            if recent || self.since.elapsed() < Duration::from_secs(6) {
                return false;
            }
            self.last_start = Some(Instant::now());
            let conf = if std::path::Path::new("/ora/system").is_dir() {
                CONF
            } else {
                "/tmp/wpa_supplicant.conf"
            };
            let has_ctrl = std::fs::read_to_string(conf)
                .is_ok_and(|c| c.contains("ctrl_interface="));
            if !has_ctrl {
                let old = std::fs::read_to_string(conf).unwrap_or_default();
                let _ = std::fs::write(
                    conf,
                    format!("ctrl_interface=/var/run/wpa_supplicant
update_config=1
{old}"),
                );
            }
            sh("ip", &["link", "set", dev, "up"]);
            if running("wpa_supplicant") {
                // Just started by the boot script: give it time to make its socket.
                if self.since.elapsed() < Duration::from_secs(30) {
                    self.last_start = None;
                    return false;
                }
                self.say("wpa_supplicant runs but has no socket; starting it again");
                sh("killall", &["wpa_supplicant"]);
                std::thread::sleep(Duration::from_millis(500));
            } else {
                self.say(&format!("{dev} is there, starting wpa_supplicant"));
            }
            if !sh("wpa_supplicant", &["-B", "-i", dev, "-D", "nl80211", "-c", conf]) {
                self.say("wpa_supplicant didn't start");
            }
            if !running("udhcpc") {
                sh("udhcpc", &["-i", dev, "-b", "-A", "10", "-x", "hostname:ora"]);
            }
            false
        }
    }

    struct Ctrl {
        sock: UnixDatagram,
        local: PathBuf,
        /// Events that came in while waiting for a reply.
        events: Vec<String>,
    }

    impl Ctrl {
        fn open() -> Option<Ctrl> {
            let path = ctrl_path(&iface()?);
            let local = PathBuf::from(format!("/tmp/ora-wpa-{}", std::process::id()));
            let _ = std::fs::remove_file(&local);
            let sock = UnixDatagram::bind(&local).ok()?;
            if sock.connect(&path).is_err() {
                let _ = std::fs::remove_file(&local);
                return None;
            }
            let mut c = Ctrl {
                sock,
                local,
                events: Vec::new(),
            };
            (c.ask("ATTACH")? == "OK").then_some(c)
        }

        /// Sends a command and waits up to 3 s for its reply. A late reply to an earlier
        /// command still on the socket is dropped first, so replies never get out of step.
        fn ask(&mut self, cmd: &str) -> Option<String> {
            self.pending();
            self.sock.send(cmd.as_bytes()).ok()?;
            self.sock
                .set_read_timeout(Some(Duration::from_secs(3)))
                .ok()?;
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                let n = self.sock.recv(&mut buf).ok()?;
                let msg = String::from_utf8_lossy(&buf[..n]).trim_end().to_string();
                // Unsolicited events start with "<level>".
                if msg.starts_with('<') {
                    self.events.push(msg);
                    continue;
                }
                return Some(msg);
            }
        }

        /// Reads what is waiting on the socket without blocking: events are kept, stray
        /// replies dropped.
        fn pending(&mut self) {
            let _ = self.sock.set_nonblocking(true);
            let mut buf = vec![0u8; 256 * 1024];
            while let Ok(n) = self.sock.recv(&mut buf) {
                let msg = String::from_utf8_lossy(&buf[..n]).trim_end().to_string();
                if msg.starts_with('<') {
                    self.events.push(msg);
                } else {
                    eprintln!("ora: Wi-Fi: dropped a late reply: {}", first_line(&msg));
                }
            }
            let _ = self.sock.set_nonblocking(false);
        }

        /// Events waiting on the socket, without blocking.
        fn drain(&mut self) -> Vec<String> {
            self.pending();
            std::mem::take(&mut self.events)
        }
    }

    impl Drop for Ctrl {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.local);
        }
    }

    fn first_line(s: &str) -> &str {
        s.lines().next().unwrap_or("")
    }

    /// The wlan radio's rfkill switches, for the log: "soft 0 hard 0".
    fn rfkill_state() -> String {
        let Ok(dir) = std::fs::read_dir("/sys/class/rfkill") else {
            return "no rfkill".to_string();
        };
        let mut out = Vec::new();
        for e in dir.flatten() {
            let p = e.path();
            let read = |f: &str| std::fs::read_to_string(p.join(f)).unwrap_or_default();
            if read("type").trim() == "wlan" {
                out.push(format!("soft {} hard {}", read("soft").trim(), read("hard").trim()));
            }
        }
        if out.is_empty() {
            "no wlan rfkill".to_string()
        } else {
            out.join(", ")
        }
    }

    /// The wlan radio's rfkill switch: `/sys/class/rfkill/rfkillN/soft`.
    fn radio(on: bool) {
        let Ok(dir) = std::fs::read_dir("/sys/class/rfkill") else {
            return;
        };
        for e in dir.flatten() {
            let p = e.path();
            let kind = std::fs::read_to_string(p.join("type")).unwrap_or_default();
            if kind.trim() == "wlan" {
                let _ = std::fs::write(p.join("soft"), if on { "0" } else { "1" });
            }
        }
    }

    /// The network's name in wpa_supplicant's hex form, which needs no quoting.
    fn hex(s: &str) -> String {
        s.bytes().map(|b| format!("{b:02x}")).collect()
    }

    /// wpa_supplicant prints names with \xNN escapes for anything unusual.
    fn unescape(s: &str) -> String {
        let b = s.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'\\' && i + 1 < b.len() {
                if b[i + 1] == b'x' && i + 3 < b.len() {
                    let hex = std::str::from_utf8(&b[i + 2..i + 4]).ok();
                    if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                        out.push(v);
                        i += 4;
                        continue;
                    }
                }
                out.push(b[i + 1]);
                i += 2;
                continue;
            }
            out.push(b[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    /// Saved networks: name → wpa_supplicant's id.
    fn saved(c: &mut Ctrl) -> Vec<(String, String)> {
        let Some(list) = c.ask("LIST_NETWORKS") else {
            return Vec::new();
        };
        list.lines()
            .skip(1)
            .filter_map(|l| {
                let mut f = l.split('\t');
                let id = f.next()?.to_string();
                let ssid = unescape(f.next()?);
                Some((ssid, id))
            })
            .collect()
    }

    fn scan_results(c: &mut Ctrl, saved: &[(String, String)]) -> Vec<Net> {
        let Some(text) = c.ask("SCAN_RESULTS") else {
            return Vec::new();
        };
        let mut nets: Vec<Net> = Vec::new();
        // bssid / frequency / signal level / flags / ssid
        for l in text.lines().skip(1) {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 5 || f[4].is_empty() {
                continue;
            }
            let ssid = unescape(f[4]);
            if ssid.chars().all(|c| c == '\0') {
                continue;
            }
            let signal = f[2].parse().unwrap_or(-90);
            let secure = f[3].contains("WPA") || f[3].contains("RSN") || f[3].contains("SAE");
            match nets.iter_mut().find(|n| n.ssid == ssid) {
                Some(n) => n.signal = n.signal.max(signal),
                None => nets.push(Net {
                    saved: saved.iter().any(|(s, _)| *s == ssid),
                    ssid,
                    signal,
                    secure,
                }),
            }
        }
        nets.sort_by_key(|n| -n.signal);
        nets
    }

    /// Asks udhcpc for a fresh address on the network just joined.
    fn renew_address() {
        let _ = std::process::Command::new("killall")
            .args(["-USR2", "udhcpc"])
            .status();
        let _ = std::process::Command::new("killall")
            .args(["-USR1", "udhcpc"])
            .status();
    }

    pub fn run(rx: Receiver<Cmd>, state: Arc<Mutex<State>>, on: bool) {
        let set = |f: &mut dyn FnMut(&mut State)| {
            if let Ok(mut s) = state.lock() {
                f(&mut s)
            }
        };
        radio(on);
        let mut bring = Bring::new();
        let mut ctrl: Option<Ctrl> = None;
        let mut last_status = Instant::now() - Duration::from_secs(10);
        let mut last_try = Instant::now() - Duration::from_secs(10);
        // The network being joined: name, wpa_supplicant's id, whether ora added it, since.
        let mut joining: Option<(String, String, bool, Instant)> = None;
        let mut was_connected: Option<String> = None;
        // A scan is wanted: asked for, and not yet started (wpa_supplicant was busy, or not
        // there yet). Tried again every 2 s until it takes.
        let mut want_scan = on;
        let mut scan_tried = Instant::now() - Duration::from_secs(10);
        let mut radio_on = on;
        let mut country: Option<String> = None;
        let mut country_set = false;
        let mut last_state = String::new();
        loop {
            let cmd = match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(c) => Some(c),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            };
            if ctrl.is_none() && last_try.elapsed() > Duration::from_secs(2) {
                last_try = Instant::now();
                let missing = bring.step();
                ctrl = Ctrl::open();
                let ok = ctrl.is_some();
                set(&mut |s| {
                    s.available = ok;
                    s.missing = missing && !ok;
                });
                if ok {
                    eprintln!("ora: Wi-Fi is ready ({})", rfkill_state());
                    want_scan = radio_on;
                    country_set = false;
                }
            }
            let Some(c) = ctrl.as_mut() else {
                match cmd {
                    Some(Cmd::Power(on)) => {
                        radio(on);
                        radio_on = on;
                        want_scan = on;
                        set(&mut |s| s.on = on);
                    }
                    Some(Cmd::Scan) => want_scan = radio_on,
                    Some(Cmd::Country(cc)) => {
                        country = Some(cc);
                        country_set = false;
                    }
                    _ => {}
                }
                continue;
            };

            if !country_set {
                country_set = true;
                if let Some(cc) = &country {
                    let r = c.ask(&format!("SET country {cc}"));
                    eprintln!("ora: Wi-Fi: country {cc}: {}", r.as_deref().unwrap_or("no answer"));
                }
            }

            match cmd {
                Some(Cmd::Scan) => want_scan = radio_on,
                Some(Cmd::Country(cc)) => {
                    let r = c.ask(&format!("SET country {cc}"));
                    eprintln!("ora: Wi-Fi: country {cc}: {}", r.as_deref().unwrap_or("no answer"));
                    country = Some(cc);
                }
                Some(Cmd::Power(on)) => {
                    radio(on);
                    radio_on = on;
                    want_scan = on;
                    eprintln!("ora: Wi-Fi: radio {} ({})", if on { "on" } else { "off" }, rfkill_state());
                    set(&mut |s| {
                        s.on = on;
                        if !on {
                            s.nets.clear();
                            s.connected = None;
                            s.ip = None;
                            s.joining = None;
                        }
                    });
                    if on {
                        // The interface takes a moment to come back after rfkill; the scan
                        // is retried until wpa_supplicant takes it.
                        c.ask("RECONNECT");
                        scan_tried = Instant::now() - Duration::from_secs(1);
                    }
                }
                Some(Cmd::Forget(ssid)) => {
                    for (s, id) in saved(c) {
                        if s == ssid {
                            c.ask(&format!("REMOVE_NETWORK {id}"));
                        }
                    }
                    c.ask("SAVE_CONFIG");
                }
                Some(Cmd::Join { ssid, psk }) => {
                    let known = saved(c).into_iter().find(|(s, _)| *s == ssid);
                    let (id, added) = match (&known, &psk) {
                        // Saved, and no new password: join as before.
                        (Some((_, id)), None) => (Some(id.clone()), false),
                        _ => {
                            if let Some((_, id)) = &known {
                                c.ask(&format!("REMOVE_NETWORK {id}"));
                            }
                            let id = c.ask("ADD_NETWORK").filter(|r| r.parse::<u32>().is_ok());
                            if let Some(id) = &id {
                                c.ask(&format!("SET_NETWORK {id} ssid {}", hex(&ssid)));
                                // For hidden networks too.
                                c.ask(&format!("SET_NETWORK {id} scan_ssid 1"));
                                match &psk {
                                    Some(p) => {
                                        // A passphrase is 8 to 63 characters; anything
                                        // else is refused here, and counts as wrong.
                                        let ok = c.ask(&format!("SET_NETWORK {id} psk \"{p}\""));
                                        if ok.as_deref() != Some("OK") {
                                            c.ask(&format!("REMOVE_NETWORK {id}"));
                                            set(&mut |s| {
                                                s.failed =
                                                    Some((ssid.clone(), Failed::WrongPassword))
                                            });
                                            continue;
                                        }
                                        // WPA3 where the build has it, else WPA2.
                                        let both = c.ask(&format!(
                                            "SET_NETWORK {id} key_mgmt WPA-PSK SAE"
                                        ));
                                        if both.as_deref() != Some("OK") {
                                            c.ask(&format!("SET_NETWORK {id} key_mgmt WPA-PSK"));
                                        }
                                        c.ask(&format!("SET_NETWORK {id} ieee80211w 1"));
                                    }
                                    None => {
                                        c.ask(&format!("SET_NETWORK {id} key_mgmt NONE"));
                                    }
                                }
                            }
                            (id, true)
                        }
                    };
                    match id {
                        Some(id) => {
                            c.ask(&format!("SELECT_NETWORK {id}"));
                            // SELECT disables the others; let them be joined again later.
                            for (_, other) in saved(c) {
                                if other != id {
                                    c.ask(&format!("ENABLE_NETWORK {other}"));
                                }
                            }
                            set(&mut |s| {
                                s.joining = Some(ssid.clone());
                                s.failed = None;
                            });
                            joining = Some((ssid, id, added, Instant::now()));
                        }
                        None => set(&mut |s| s.failed = Some((ssid.clone(), Failed::NoAnswer))),
                    }
                }
                None => {}
            }

            if want_scan && scan_tried.elapsed() > Duration::from_secs(2) {
                scan_tried = Instant::now();
                let r = c.ask("SCAN");
                match r.as_deref() {
                    Some("OK") => want_scan = false,
                    // One is already under way: its results will come.
                    Some("FAIL-BUSY") => want_scan = false,
                    other => eprintln!(
                        "ora: Wi-Fi: scan refused ({}), state {}, {}",
                        other.unwrap_or("no answer"),
                        last_state,
                        rfkill_state()
                    ),
                }
            }

            // Events: scans finishing, joins working or failing.
            let mut wrong_key = false;
            let mut connected_event = false;
            let mut scanned = false;
            for e in c.drain() {
                if e.contains("CTRL-EVENT-SCAN-RESULTS") {
                    scanned = true;
                } else if e.contains("CTRL-EVENT-SCAN-FAILED") {
                    eprintln!("ora: Wi-Fi: {e}");
                    want_scan = radio_on;
                } else if e.contains("REGDOM")
                    || e.contains("DISCONNECTED")
                    || e.contains("SSID-TEMP-DISABLED")
                    || e.contains("ASSOC-REJECT")
                    || e.contains("AUTH-REJECT")
                {
                    eprintln!("ora: Wi-Fi: {e}");
                } else if e.contains("CTRL-EVENT-CONNECTED") {
                    connected_event = true;
                } else if e.contains("WRONG_KEY") || e.contains("4-Way Handshake failed") {
                    wrong_key = true;
                } else if e.contains("CTRL-EVENT-TERMINATING") {
                    ctrl = None;
                    set(&mut |s| s.available = false);
                    break;
                }
            }
            let Some(c) = ctrl.as_mut() else {
                continue;
            };
            if scanned {
                let sv = saved(c);
                let nets = scan_results(c, &sv);
                let names: Vec<String> = nets
                    .iter()
                    .map(|n| format!("{} ({} dBm)", n.ssid, n.signal))
                    .collect();
                eprintln!("ora: Wi-Fi: scan found {}: {}", nets.len(), names.join(", "));
                if radio_on {
                    set(&mut |s| s.nets = nets.clone());
                }
            }
            if let Some((ssid, id, added, at)) = joining.clone() {
                let give_up = at.elapsed() > Duration::from_secs(25);
                if wrong_key || give_up {
                    if added {
                        c.ask(&format!("REMOVE_NETWORK {id}"));
                    }
                    let why = if wrong_key {
                        Failed::WrongPassword
                    } else {
                        Failed::NoAnswer
                    };
                    set(&mut |s| {
                        s.joining = None;
                        s.failed = Some((ssid.clone(), why.clone()));
                    });
                    joining = None;
                    c.ask("RECONNECT");
                }
            }

            if connected_event || last_status.elapsed() > Duration::from_secs(2) {
                last_status = Instant::now();
                let Some(st) = c.ask("STATUS") else {
                    ctrl = None;
                    set(&mut |s| s.available = false);
                    continue;
                };
                let field = |k: &str| {
                    st.lines()
                        .find_map(|l| l.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
                        .map(str::to_string)
                };
                let state_now = field("wpa_state").unwrap_or_default();
                if state_now != last_state {
                    eprintln!("ora: Wi-Fi: {state_now}");
                    last_state = state_now;
                }
                let done = last_state == "COMPLETED";
                let ssid = field("ssid").map(|s| unescape(&s)).filter(|_| done);
                let ip = field("ip_address").filter(|_| done);
                if ssid.is_some() && ssid != was_connected {
                    // A new network: save it, and get an address on it.
                    c.ask("SAVE_CONFIG");
                    renew_address();
                }
                was_connected = ssid.clone();
                if let Some((j, ..)) = &joining {
                    if ssid.as_deref() == Some(j) {
                        joining = None;
                        set(&mut |s| s.joining = None);
                    }
                }
                set(&mut |s| {
                    s.connected = ssid.clone();
                    s.ip = ip.clone();
                });
            }
        }
    }
}
