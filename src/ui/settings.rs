//! Settings: six tabs in one capsule, each a column of cards. Changes apply at once and
//! are saved to `ora.conf`.

use super::cards::{self, column_scroll, tops, Card, Id, Kind, Outcome};
use super::keys::Field;
use super::{App, From, Screen, EDGE, LR};
use crate::anim::{Fade, Spring, GLIDE, SNAP};
use crate::art::Icon;
use crate::gfx::{black, white, RR, W};
use crate::input::{Button, Press};
use crate::model::{Model, Sort};
use crate::platform;
use crate::power;
use crate::store::Conf;
use crate::text::{self, Style};
use crate::update::Phase;
use crate::bt;
use crate::wifi::{self, Cmd};
use std::time::{Duration, Instant};

const COL_X: f32 = 340.0;
const COL_W: f32 = 1240.0;
const COL_Y: f32 = 252.0;
const TABS_Y: f32 = 128.0;
const TAB: Style = Style {
    size: 30.0,
    line: 40.0,
    weight: 700,
    track: 0.0,
};
const CHIP: Style = Style {
    size: 22.0,
    line: 40.0,
    weight: 800,
    track: 0.0,
};

const WIFI_TAB: usize = 1;
const BT_TAB: usize = 2;
/// Networks listed at most.
const MAX_NETS: usize = 12;

/// Dim screen and Sleep: the choices, and after how long.
const DIM_OPTS: [&str; 4] = ["1 min", "2 min", "5 min", "Never"];
const DIM_SECS: [Option<u64>; 4] = [Some(60), Some(120), Some(300), None];
const SLEEP_OPTS: [&str; 4] = ["2 min", "5 min", "10 min", "Never"];
const SLEEP_SECS: [Option<u64>; 4] = [Some(120), Some(300), Some(600), None];

/// Time zones, west to east: the city shown, the zone's name, and the city's country
/// (ISO 3166), which sets the Wi-Fi channels the radio may use. UTC has no country: the radio
/// keeps to what is allowed everywhere.
pub const ZONES: [(&str, &str, &str); 46] = [
    ("Honolulu", "Pacific/Honolulu", "US"),
    ("Anchorage", "America/Anchorage", "US"),
    ("Los Angeles", "America/Los_Angeles", "US"),
    ("Denver", "America/Denver", "US"),
    ("Phoenix", "America/Phoenix", "US"),
    ("Chicago", "America/Chicago", "US"),
    ("Mexico City", "America/Mexico_City", "MX"),
    ("New York", "America/New_York", "US"),
    ("Halifax", "America/Halifax", "CA"),
    ("São Paulo", "America/Sao_Paulo", "BR"),
    ("Buenos Aires", "America/Argentina/Buenos_Aires", "AR"),
    ("UTC", "Etc/UTC", ""),
    ("London", "Europe/London", "GB"),
    ("Dublin", "Europe/Dublin", "IE"),
    ("Lisbon", "Europe/Lisbon", "PT"),
    ("Lagos", "Africa/Lagos", "NG"),
    ("Amsterdam", "Europe/Amsterdam", "NL"),
    ("Brussels", "Europe/Brussels", "BE"),
    ("Paris", "Europe/Paris", "FR"),
    ("Berlin", "Europe/Berlin", "DE"),
    ("Madrid", "Europe/Madrid", "ES"),
    ("Rome", "Europe/Rome", "IT"),
    ("Stockholm", "Europe/Stockholm", "SE"),
    ("Warsaw", "Europe/Warsaw", "PL"),
    ("Athens", "Europe/Athens", "GR"),
    ("Helsinki", "Europe/Helsinki", "FI"),
    ("Cairo", "Africa/Cairo", "EG"),
    ("Johannesburg", "Africa/Johannesburg", "ZA"),
    ("Istanbul", "Europe/Istanbul", "TR"),
    ("Moscow", "Europe/Moscow", "RU"),
    ("Dubai", "Asia/Dubai", "AE"),
    ("Karachi", "Asia/Karachi", "PK"),
    ("Delhi", "Asia/Kolkata", "IN"),
    ("Bangkok", "Asia/Bangkok", "TH"),
    ("Jakarta", "Asia/Jakarta", "ID"),
    ("Singapore", "Asia/Singapore", "SG"),
    ("Hong Kong", "Asia/Hong_Kong", "HK"),
    ("Shanghai", "Asia/Shanghai", "CN"),
    ("Taipei", "Asia/Taipei", "TW"),
    ("Perth", "Australia/Perth", "AU"),
    ("Seoul", "Asia/Seoul", "KR"),
    ("Tokyo", "Asia/Tokyo", "JP"),
    ("Adelaide", "Australia/Adelaide", "AU"),
    ("Brisbane", "Australia/Brisbane", "AU"),
    ("Sydney", "Australia/Sydney", "AU"),
    ("Auckland", "Pacific/Auckland", "NZ"),
];

/// The Wi-Fi country for time zone `tz`, if it has one.
pub fn country(tz: &str) -> Option<&'static str> {
    ZONES
        .iter()
        .find(|z| z.1 == tz && !z.2.is_empty())
        .map(|z| z.2)
}

pub struct SettingsState {
    pub tabs: Vec<(&'static str, Vec<Card>)>,
    tab: usize,
    focus: Vec<usize>,
    scroll: Spring,
    slide: Spring,
    fade: Fade,
    pill_x: Spring,
    pill_w: Spring,
    pill_snap: bool,
    pub from: From,
    /// The networks behind `Id::Net(i)`, by name.
    nets: Vec<String>,
    /// What the Wi-Fi tab shows, to rebuild it only when that changes.
    wifi_shown: String,
    last_scan: Option<Instant>,
    /// The Bluetooth devices behind `Id::Dev(i)`, by address.
    devs: Vec<String>,
    bt_shown: String,
    /// The Bluetooth tab is open, so the thread scans.
    bt_watch: bool,
    /// Settings that live in sheets (time zone, 24-hour clock, Get videos, the ScreenScraper
    /// account): kept here so they are found, saved and kept up to date like the rest. Each
    /// sheet shows copies and writes changes back.
    hidden: Vec<Card>,
}

fn zone_index(tz: Option<&str>) -> usize {
    let utc = ZONES.iter().position(|z| z.0 == "UTC").unwrap_or(0);
    tz.and_then(|t| ZONES.iter().position(|z| z.1 == t))
        .unwrap_or(utc)
}

impl SettingsState {
    pub fn new(m: &Model, conf: &Conf) -> SettingsState {
        let games = games_text(m.games.len());
        let cities: Vec<&'static str> = ZONES.iter().map(|z| z.0).collect();
        let hidden = vec![
            Card::pick(
                Id::TimeZone,
                "Time zone",
                &cities,
                zone_index(conf.get("time_zone")),
            ),
            Card::switch(Id::Clock24, "24-hour clock", conf.flag("clock_24h", false)),
            Card::task(Id::Videos, "Get videos"),
            Card::link(Id::SsAccount, "ScreenScraper login", ""),
            Card::link(Id::SsDev, "ScreenScraper developer key", ""),
        ];
        let tabs = vec![
            (
                "Display & Sound",
                vec![
                    Card::slider(
                        Id::Brightness,
                        "Brightness",
                        conf.num("brightness", 60).min(100),
                        Icon::Sun,
                    ),
                    Card::slider(
                        Id::Volume,
                        "Volume",
                        conf.num("volume", 60).min(100),
                        Icon::Volume,
                    ),
                    Card::switch(
                        Id::BatteryPct,
                        "Battery percentage",
                        conf.flag("battery_percent", false),
                    ),
                    Card::switch(
                        Id::ReduceTransparency,
                        "Reduce transparency",
                        conf.flag("reduce_transparency", false),
                    ),
                ],
            ),
            (
                "Wi-Fi",
                vec![Card::switch(Id::WifiOn, "Wi-Fi", conf.flag("wifi", true))],
            ),
            (
                "Bluetooth",
                vec![Card::switch(Id::BtOn, "Bluetooth", conf.flag("bluetooth", true))],
            ),
            (
                "Power",
                vec![
                    Card::choice(
                        Id::Performance,
                        "Performance",
                        &power::PERFORMANCE,
                        conf.num("performance", 1).min(2) as usize,
                    ),
                    Card::choice(Id::Fan, "Fan", &power::FAN, conf.num("fan", 1).min(2) as usize),
                    Card::choice(
                        Id::Dim,
                        "Dim screen after",
                        &DIM_OPTS,
                        conf.num("dim", 1).min(3) as usize,
                    ),
                    Card::choice(
                        Id::Sleep,
                        "Sleep after",
                        &SLEEP_OPTS,
                        conf.num("sleep", 1).min(3) as usize,
                    ),
                ],
            ),
            (
                "Controls",
                vec![
                    Card::switch(Id::Vibration, "Vibration", conf.flag("vibration", true)),
                    Card::switch(
                        Id::StickFocus,
                        "Stick moves focus",
                        conf.flag("stick_moves_focus", true),
                    ),
                    Card::slider(
                        Id::DeadZone,
                        "Stick dead zone",
                        conf.num("dead_zone", 30).min(100),
                        Icon::Settings,
                    ),
                ],
            ),
            (
                "Games",
                vec![
                    Card::link(Id::AddGames, "Add games over Wi-Fi", ""),
                    Card::action(Id::Rescan, "Refresh library", &games),
                    Card::task(Id::BoxArt, "Box art"),
                    Card::link(Id::VideosSheet, "Videos", ""),
                    Card::choice(
                        Id::ConsoleNames,
                        "Console names",
                        &["Americas", "Europe", "Japan"],
                        conf.num("console_names", 0).min(2) as usize,
                    ),
                    Card::link(Id::Files, "Files", &files_text(m)),
                ],
            ),
            (
                "System",
                vec![
                    Card::task(Id::Update, "Software update"),
                    Card::link(Id::DateTime, "Date and time", ""),
                    Card::link(Id::About, "About", &version_text().0),
                ],
            ),
        ];
        let n = tabs.len();
        SettingsState {
            tabs,
            tab: 0,
            focus: vec![0; n],
            scroll: Spring::px(0.0, GLIDE),
            slide: Spring::px(0.0, GLIDE),
            fade: Fade::new(1.0, 180.0, 120.0),
            pill_x: Spring::px(0.0, SNAP),
            pill_w: Spring::px(0.0, SNAP),
            pill_snap: true,
            from: From::Home,
            nets: Vec::new(),
            wifi_shown: String::new(),
            last_scan: None,
            devs: Vec::new(),
            bt_shown: String::new(),
            bt_watch: false,
            hidden,
        }
    }

    /// Writes every setting into `conf`.
    pub fn to_conf(&self, conf: &mut Conf) {
        conf.set("brightness", self.level(Id::Brightness));
        conf.set("volume", self.level(Id::Volume));
        conf.set("dim", self.choice(Id::Dim));
        conf.set("sleep", self.choice(Id::Sleep));
        conf.set_flag("battery_percent", self.battery_pct());
        conf.set_flag("reduce_transparency", self.on(Id::ReduceTransparency));
        conf.set_flag("wifi", self.wifi_on());
        conf.set_flag("bluetooth", self.bt_on());
        conf.set_flag("stick_moves_focus", self.on(Id::StickFocus));
        conf.set("dead_zone", self.level(Id::DeadZone));
        conf.set_flag("vibration", self.vibration());
        conf.set("performance", self.choice(Id::Performance));
        conf.set("fan", self.choice(Id::Fan));
        conf.set("console_names", self.choice(Id::ConsoleNames));
        conf.set("time_zone", self.time_zone());
        conf.set_flag("clock_24h", self.clock24());
    }

    /// The Wi-Fi tab from the Wi-Fi thread's state: the switch, then the networks.
    /// Rebuilt only when what it shows changes; focus stays on the same network.
    fn build_wifi(&mut self, st: &wifi::State) {
        let on = self.wifi_on();
        let mut list: Vec<&wifi::Net> = st.nets.iter().collect();
        // The network in use first, then saved ones, then by signal.
        list.sort_by_key(|n| {
            (
                st.connected.as_deref() != Some(&n.ssid),
                !n.saved,
                -n.signal,
            )
        });
        list.truncate(MAX_NETS);
        let shown = format!(
            "{on} {} {} {:?} {:?} {}",
            st.available,
            st.missing,
            st.connected,
            st.joining,
            list.iter()
                .map(|n| format!("{}|{}|{}|{}", n.ssid, n.secure, n.saved, wifi::bars(n.signal)))
                .collect::<Vec<_>>()
                .join(";")
        );
        if shown == self.wifi_shown {
            return;
        }
        self.wifi_shown = shown;
        let mut v = vec![Card::switch(Id::WifiOn, "Wi-Fi", on)];
        self.nets.clear();
        if on {
            if st.missing {
                v.push(Card::info(Id::Info, "Wi-Fi not found", ""));
            } else if !st.available {
                v.push(Card::waiting("Starting Wi-Fi"));
            } else if list.is_empty() {
                v.push(Card::waiting("Looking for networks"));
            }
            for (i, n) in list.iter().enumerate() {
                self.nets.push(n.ssid.clone());
                v.push(Card::new(
                    Id::Net(i as u8),
                    &n.ssid,
                    Kind::Net {
                        secure: n.secure,
                        joined: st.connected.as_deref() == Some(&n.ssid),
                        saved: n.saved,
                        joining: st.joining.as_deref() == Some(&n.ssid),
                        bars: wifi::bars(n.signal),
                    },
                ));
            }
            if st.available {
                v.push(Card::link(Id::JoinOther, "Join other network", ""));
            }
        }
        self.replace_tab(WIFI_TAB, v);
    }

    /// The Bluetooth tab: the switch, then connected, paired and nearby devices. Rebuilt
    /// only when what it shows changes; focus stays on the same device.
    fn build_bt(&mut self, st: &bt::State) {
        let on = self.bt_on();
        let list: Vec<&bt::Dev> = st.devices.iter().take(MAX_NETS).collect();
        let shown = format!(
            "{on} {} {:?} {}",
            st.available,
            st.busy,
            list.iter()
                .map(|d| format!("{}|{}|{}|{}", d.mac, d.name, d.paired, d.connected))
                .collect::<Vec<_>>()
                .join(";")
        );
        if shown == self.bt_shown {
            return;
        }
        self.bt_shown = shown;
        let mut v = vec![Card::switch(Id::BtOn, "Bluetooth", on)];
        self.devs.clear();
        if on {
            let wait = if !st.available {
                Some("Starting Bluetooth")
            } else if list.is_empty() {
                Some("Looking for devices")
            } else {
                None
            };
            if let Some(w) = wait {
                v.push(Card::waiting(w));
            }
            for (i, d) in list.iter().enumerate() {
                self.devs.push(d.mac.clone());
                let busy = st.busy.as_deref() == Some(&d.mac);
                let (value, a) = match (d.connected, d.paired) {
                    _ if busy => ("", None),
                    (true, _) => ("Connected", Some("Open")),
                    (false, true) => ("", Some("Connect")),
                    (false, false) => ("", Some("Pair")),
                };
                v.push(Card::new(
                    Id::Dev(i as u8),
                    &d.name,
                    Kind::Task {
                        value: value.to_string(),
                        busy,
                        progress: None,
                        a,
                    },
                ));
            }
        }
        self.replace_tab(BT_TAB, v);
    }

    /// Puts `cards` in tab `tab`, keeping the focus on the card with the same label (the same
    /// network or device) if it is still there, else at the same place. `cards` is never
    /// empty: both lists start with their switch.
    fn replace_tab(&mut self, tab: usize, cards: Vec<Card>) {
        let old = &self.tabs[tab].1;
        let label = old.get(self.focus[tab]).map(|c| c.label.as_str());
        let f = label
            .and_then(|l| cards.iter().position(|c| c.label == l))
            .unwrap_or(self.focus[tab].min(cards.len() - 1));
        self.tabs[tab].1 = cards;
        self.focus[tab] = f;
    }

    pub fn find(&self, id: Id) -> Option<&Card> {
        self.tabs
            .iter()
            .flat_map(|t| t.1.iter())
            .chain(&self.hidden)
            .find(|c| c.id == id)
    }

    pub fn find_mut(&mut self, id: Id) -> Option<&mut Card> {
        self.tabs
            .iter_mut()
            .flat_map(|t| t.1.iter_mut())
            .chain(&mut self.hidden)
            .find(|c| c.id == id)
    }

    /// Sets a stored setting from outside its tab: the Date and time sheet, the Quick menu's
    /// Performance tile, F3. `i` for a pick or choice, `on` for a switch.
    pub(super) fn set_value(&mut self, id: Id, i: usize, on: bool) {
        match self.find_mut(id).map(|c| &mut c.kind) {
            Some(Kind::Pick { i: x, .. }) => *x = i,
            Some(Kind::Choice { i: x, pill, .. }) => {
                *x = i;
                pill.jump(i as f32);
            }
            Some(Kind::Switch { on: x, knob, .. }) => {
                *x = on;
                knob.jump(if on { 1.0 } else { 0.0 });
            }
            _ => {}
        }
    }

    pub fn level(&self, id: Id) -> u8 {
        self.find(id).and_then(|c| c.value()).unwrap_or(50)
    }

    pub fn set_level(&mut self, id: Id, v: u8) {
        if let Some(Card {
            kind: Kind::Slider { v: x, .. },
            ..
        }) = self.find_mut(id)
        {
            *x = v;
        }
    }

    pub fn choice(&self, id: Id) -> usize {
        match self.find(id).map(|c| &c.kind) {
            Some(Kind::Choice { i, .. }) => *i,
            _ => 0,
        }
    }

    fn on(&self, id: Id) -> bool {
        self.find(id).is_some_and(|c| c.is_on())
    }

    pub fn reduce_transparency(&self) -> bool {
        self.on(Id::ReduceTransparency)
    }

    pub fn battery_pct(&self) -> bool {
        self.on(Id::BatteryPct)
    }

    pub fn wifi_on(&self) -> bool {
        self.on(Id::WifiOn)
    }

    pub fn bt_on(&self) -> bool {
        self.on(Id::BtOn)
    }

    pub fn clock24(&self) -> bool {
        self.on(Id::Clock24)
    }

    pub fn stick_nav(&self) -> bool {
        self.on(Id::StickFocus)
    }

    pub fn vibration(&self) -> bool {
        self.on(Id::Vibration)
    }

    /// The stick dead zone, 0 to 0.5 of the stick's reach.
    pub fn dead_zone(&self) -> f32 {
        self.level(Id::DeadZone) as f32 / 200.0
    }

    pub fn dim_after(&self) -> Option<Duration> {
        DIM_SECS[self.choice(Id::Dim).min(3)].map(Duration::from_secs)
    }

    pub fn sleep_after(&self) -> Option<Duration> {
        SLEEP_SECS[self.choice(Id::Sleep).min(3)].map(Duration::from_secs)
    }

    pub fn time_zone(&self) -> &'static str {
        match self.find(Id::TimeZone).map(|c| &c.kind) {
            Some(Kind::Pick { i, .. }) => ZONES[(*i).min(ZONES.len() - 1)].1,
            _ => "Etc/UTC",
        }
    }

    pub(super) fn set_link(&mut self, id: Id, v: &str) {
        if let Some(Card {
            kind: Kind::Link { value },
            ..
        }) = self.find_mut(id)
        {
            if value != v {
                *value = v.to_string();
            }
        }
    }

    /// A task card (Box art, Videos): its value, how far it has got while running, and what
    /// A does.
    pub(super) fn set_task(
        &mut self,
        id: Id,
        v: String,
        progress: Option<f32>,
        a: Option<&'static str>,
    ) {
        if let Some(Card {
            kind:
                Kind::Task {
                    value,
                    busy,
                    progress: p,
                    a: x,
                },
            ..
        }) = self.find_mut(id)
        {
            *value = v;
            *busy = false;
            *p = progress;
            *x = a;
        }
    }
}

/// "Build 57" and its commit "3f9c2a1", or the crate's version for a build made by hand.
pub(super) fn version_text() -> (String, String) {
    match crate::update::current() {
        (0, _) => (format!("ora {}", env!("CARGO_PKG_VERSION")), String::new()),
        (b, c) => (format!("Build {b}"), c),
    }
}

/// The Files row's value: the card's free space.
fn files_text(m: &Model) -> String {
    m.games_dir
        .as_deref()
        .map(platform::storage_text)
        .unwrap_or_default()
}

pub fn games_text(n: usize) -> String {
    match n {
        0 => "No games".to_string(),
        1 => "1 game".to_string(),
        n => format!("{n} games"),
    }
}

impl App {
    /// Opens Settings on the tab called `name`.
    pub(super) fn settings_open_tab(&mut self, from: From, name: &str) {
        if let Some(t) = self.settings.tabs.iter().position(|t| t.0 == name) {
            self.settings.tab = t;
            self.settings.focus[t] = 0;
        }
        self.settings_open(from);
    }

    pub(super) fn settings_open(&mut self, from: From) {
        self.settings.from = from;
        self.settings.pill_snap = true;
        let card = files_text(&self.m);
        self.settings.set_link(Id::Files, &card);
        self.settings.last_scan = None;
        self.go(Screen::Settings);
        self.settings_scroll(true);
    }

    fn settings_cards(&self) -> &Vec<Card> {
        &self.settings.tabs[self.settings.tab].1
    }

    fn settings_scroll(&mut self, jump: bool) {
        let s = &self.settings;
        let f = s.focus[s.tab];
        let t = column_scroll(self.settings_cards(), COL_Y, f, s.scroll.target, 1000.0);
        if jump {
            self.settings.scroll.jump(t);
        } else {
            self.settings.scroll.set(t);
        }
    }

    pub(super) fn settings_press(&mut self, p: Press) {
        let tab = self.settings.tab;
        let n = self.settings_cards().len();
        let f = self.settings.focus[tab];
        match p.b {
            Button::L1 | Button::R1 if !p.repeat => {
                let dir: i32 = if p.b == Button::L1 { -1 } else { 1 };
                let next = tab as i32 + dir;
                if next < 0 || next >= self.settings.tabs.len() as i32 {
                    self.bump(if dir < 0 { Button::Left } else { Button::Right });
                    return;
                }
                let s = &mut self.settings;
                // Each tab keeps the row it had in focus.
                s.tab = next as usize;
                s.slide.jump(64.0 * dir as f32);
                s.slide.set(0.0);
                s.fade = Fade::new(0.0, 180.0, 120.0);
                s.fade.set(true);
                s.last_scan = None;
                self.ring_snap = true;
                self.settings_scroll(true);
            }
            Button::Up | Button::Down => {
                let next = if p.b == Button::Up {
                    f.checked_sub(1)
                } else {
                    Some(f + 1).filter(|&i| i < n)
                };
                match next {
                    Some(i) => {
                        self.settings.focus[tab] = i;
                        self.settings_scroll(false);
                    }
                    None => {
                        if !p.repeat {
                            self.bump(p.b);
                        }
                    }
                }
            }
            Button::B if !p.repeat => match self.settings.from {
                From::Quick => {
                    self.go(Screen::Quick);
                }
                _ => {
                    self.go(Screen::Home);
                    self.home_enter(false);
                }
            },
            Button::Left | Button::Right | Button::A => {
                if n == 0 {
                    return;
                }
                let now = self.now;
                let out = self.settings.tabs[tab].1[f].press(p, now);
                let id = self.settings.tabs[tab].1[f].id;
                match out {
                    Outcome::Changed => self.settings_changed(id),
                    Outcome::Activate => self.settings_activate(id),
                    Outcome::Bump(b) => self.bump(b),
                    Outcome::Step(_) | Outcome::None => {}
                }
            }
            _ => {}
        }
    }

    /// Puts a changed setting into effect, and saves the settings soon after.
    pub(super) fn settings_changed(&mut self, id: Id) {
        match id {
            Id::Brightness => self.brightness_apply(),
            Id::WifiOn => {
                let on = self.settings.wifi_on();
                self.wifi.send(Cmd::Power(on));
                if on {
                    self.wifi.send(Cmd::Scan);
                    self.settings.last_scan = Some(self.now);
                }
                self.net = self.wifi.state();
                self.net.on = on;
                let st = self.net.clone();
                self.settings.build_wifi(&st);
                self.settings_scroll(false);
            }
            Id::ConsoleNames => {
                let r = self.settings.choice(Id::ConsoleNames);
                self.m.set_region(r);
            }
            Id::TimeZone => {
                let tz = self.settings.time_zone();
                platform::set_time_zone(tz);
                if let Some(cc) = country(tz) {
                    self.wifi.send(Cmd::Country(cc.to_string()));
                }
                self.clock = self.clock_text();
            }
            Id::Clock24 => self.clock = self.clock_text(),
            Id::ReduceTransparency => self.saver = self.settings.reduce_transparency(),
            Id::BtOn => {
                let on = self.settings.bt_on();
                self.bt.send(bt::Cmd::Power(on));
                self.bt_st.on = on;
                let st = self.bt_st.clone();
                self.settings.build_bt(&st);
                self.settings_scroll(false);
            }
            Id::Performance => power::set_performance(self.settings.choice(Id::Performance)),
            Id::Fan => power::set_fan(self.settings.choice(Id::Fan)),
            _ => {}
        }
        self.conf_dirty = Some(self.now);
    }

    fn settings_activate(&mut self, id: Id) {
        match id {
            Id::Net(i) => {
                let Some(ssid) = self.settings.nets.get(i as usize).cloned() else {
                    return;
                };
                let Some(n) = self.net.nets.iter().find(|n| n.ssid == ssid) else {
                    return;
                };
                let no_password = n.saved || !n.secure;
                if self.net.connected.as_deref() == Some(&ssid) {
                    self.network_sheet(&ssid);
                } else if self.net.joining.is_some() {
                    // One join at a time.
                } else if no_password {
                    self.wifi.send(Cmd::Join { ssid, psk: None });
                } else {
                    self.keys_open(Field::Password(ssid));
                }
            }
            Id::Dev(i) => {
                let Some(mac) = self.settings.devs.get(i as usize).cloned() else {
                    return;
                };
                let Some(d) = self.bt_st.devices.iter().find(|d| d.mac == mac) else {
                    return;
                };
                if d.connected {
                    self.bt_sheet(&mac, &d.name.clone());
                } else if self.bt_st.busy.is_none() {
                    self.bt.send(bt::Cmd::Connect(mac));
                }
            }
            Id::JoinOther => self.keys_open(Field::Name),
            Id::DateTime => self.clock_sheet(),
            Id::VideosSheet => self.videos_sheet(),
            Id::About => self.about_sheet(),
            Id::AddGames => self.add_games_open(),
            Id::Update => match self.updater.phase() {
                Phase::Available(_) => self.updater.install(),
                Phase::Ready(_) => self.shut_down(true),
                Phase::Checking | Phase::Installing(..) => {}
                _ if !self.online() => self.toast("Connect to Wi-Fi first"),
                _ => self.updater.check(),
            },
            Id::BoxArt => self.covers_start(true),
            Id::Files => self.files_open(),
            Id::Rescan => {
                if self.play.game.is_some() {
                    self.toast("Quit the game to rescan");
                    return;
                }
                let n = self.library_reload();
                if let Some(Card {
                    kind: Kind::Action { done, .. },
                    ..
                }) = self.settings.find_mut(Id::Rescan)
                {
                    *done = games_text(n);
                }
            }
            _ => {}
        }
    }

    /// Keeps the Bluetooth tab in step with the Bluetooth thread, and has it scan while the
    /// tab is open.
    fn settings_bt(&mut self) {
        let st = self.bt_st.clone();
        self.settings.build_bt(&st);
        let watch = self.settings.tab == BT_TAB && self.screen == Screen::Settings;
        if watch != self.settings.bt_watch {
            self.settings.bt_watch = watch;
            self.bt.send(bt::Cmd::Watch(watch));
        }
    }

    /// Keeps the Wi-Fi tab in step with the Wi-Fi thread, and looks for networks every 5 s
    /// while it is open.
    fn settings_wifi(&mut self) {
        let st = self.net.clone();
        self.settings.build_wifi(&st);
        let open = self.settings.tab == WIFI_TAB && self.screen == Screen::Settings;
        let due = self
            .settings
            .last_scan
            .is_none_or(|t| self.now - t > Duration::from_secs(5));
        if open && due && self.settings.wifi_on() {
            self.settings.last_scan = Some(self.now);
            self.wifi.send(Cmd::Scan);
        }
    }

    /// Sort and Favorites only, kept with the settings.
    pub(super) fn library_conf(&mut self) {
        let sort = match self.m.sort {
            Sort::Title => "title",
            Sort::Year => "year",
            Sort::Played => "played",
        };
        self.conf.set("sort", sort);
        self.conf.set_flag("favorites_only", self.m.fav_only);
        self.conf_dirty = Some(self.now);
    }

    /// A tap: a tab opens it; a card takes the focus. Some(true) if that card already had it.
    pub(super) fn settings_tap(&mut self, x: f32, y: f32) -> Option<bool> {
        let (tabs, cap, _) = self.tab_layout();
        if cap.contains(x, y) {
            let i = tabs.iter().position(|&(tx, tw)| x >= tx && x < tx + tw)?;
            let b = if i < self.settings.tab { Button::L1 } else { Button::R1 };
            for _ in 0..i.abs_diff(self.settings.tab) {
                self.settings_press(Press { b, repeat: false });
            }
            return Some(false);
        }
        let i = self
            .settings_rects(false)
            .iter()
            .position(|r| r.contains(x, y))?;
        let tab = self.settings.tab;
        let was = self.settings.focus[tab] == i;
        if !was {
            self.settings.focus[tab] = i;
            self.settings_scroll(false);
        }
        Some(was)
    }

    fn settings_rects(&self, target: bool) -> Vec<RR> {
        let s = &self.settings;
        let scroll = if target { s.scroll.target } else { s.scroll.x };
        let slide = if target { 0.0 } else { s.slide.x };
        let cards = self.settings_cards();
        tops(cards, COL_Y)
            .into_iter()
            .zip(cards.iter())
            .map(|(y, c)| RR::new(COL_X + slide, y - scroll, COL_W, c.height(), 28.0))
            .collect()
    }

    /// The update card and the date, as they are now.
    fn settings_system(&mut self) {
        let (value, busy, progress, a): (String, bool, Option<f32>, Option<&'static str>) =
            match self.updater.phase() {
                Phase::Idle => (String::new(), false, None, Some("Check")),
                Phase::Checking => (String::new(), true, None, None),
                Phase::UpToDate => ("Up to date".into(), false, None, Some("Check")),
                Phase::Available(b) => (format!("Build {b}"), false, None, Some("Install")),
                Phase::Installing(_, p) => (String::new(), false, Some(p), None),
                Phase::Ready(_) => ("Restart to finish".into(), false, None, Some("Restart")),
                Phase::Failed(e) => (e, false, None, Some("Try again")),
            };
        if let Some(Card {
            kind:
                Kind::Task {
                    value: v,
                    busy: b,
                    progress: p,
                    a: x,
                },
            ..
        }) = self.settings.find_mut(Id::Update)
        {
            *v = value;
            *b = busy;
            *p = progress;
            *x = a;
        }
        let now = platform::now();
        let t = if self.settings.clock24() {
            now.format("%a %-d %b, %H:%M")
        } else {
            now.format("%a %-d %b, %-I:%M %p")
        };
        self.settings.set_link(Id::DateTime, &t.to_string());
    }

    pub(super) fn settings_update(&mut self) {
        self.settings_wifi();
        self.settings_bt();
        self.settings_system();
        self.covers_card();
        self.clips_card();
        self.lifts.focus(None);
        let rects = self.settings_rects(true);
        let f = self.settings.focus[self.settings.tab];
        self.ring_target = rects.get(f).copied();
    }

    pub(super) fn settings_step(&mut self, dt: f32) -> bool {
        let now = self.now;
        let s = &mut self.settings;
        let mut busy = s.scroll.step(dt);
        busy |= s.slide.step(dt);
        busy |= s.fade.step(dt);
        busy |= s.pill_x.step(dt);
        busy |= s.pill_w.step(dt);
        for (_, cards) in s.tabs.iter_mut() {
            for c in cards.iter_mut() {
                busy |= c.step(dt, now);
            }
        }
        busy
    }

    /// Tab positions inside the capsule: (x, width) of each, and the capsule's rect.
    fn tab_layout(&mut self) -> (Vec<(f32, f32)>, RR, f32) {
        let chip_w = self.t.measure("L1", CHIP) + 28.0;
        let names: Vec<&str> = self.settings.tabs.iter().map(|t| t.0).collect();
        let widths: Vec<f32> = names
            .iter()
            .map(|n| self.t.measure(n, TAB) + 60.0)
            .collect();
        let inner: f32 = widths.iter().sum::<f32>() + 4.0 * (widths.len() - 1) as f32;
        let w = 8.0 + 8.0 + chip_w + 12.0 + inner + 12.0 + chip_w + 8.0 + 8.0;
        let cap = RR::new((W - w) / 2.0, TABS_Y, w, 80.0, 40.0);
        let mut x = cap.x + 8.0 + 8.0 + chip_w + 12.0;
        let mut out = Vec::new();
        for tw in widths {
            out.push((x, tw));
            x += tw + 4.0;
        }
        (out, cap, chip_w)
    }

    pub(super) fn settings_draw(&mut self) {
        let base = self.g.alpha;
        self.t.draw(
            &mut self.g,
            "Settings",
            text::TITLE_M,
            EDGE,
            44.0,
            white(1.0),
        );

        // Tabs: one capsule, the current tab a white pill that slides on snap.
        let (tabs, cap, chip_w) = self.tab_layout();
        let (px, pw) = tabs[self.settings.tab];
        if self.settings.pill_snap {
            self.settings.pill_x.jump(px);
            self.settings.pill_w.jump(pw);
            self.settings.pill_snap = false;
        } else {
            self.settings.pill_x.set(px);
            self.settings.pill_w.set(pw);
        }
        self.glass(cap, false);
        self.chip(cap.x + 16.0, cap.cy(), "L1", chip_w);
        self.chip(cap.x + cap.w - 16.0 - chip_w, cap.cy(), "R1", chip_w);
        let pill = RR::new(
            self.settings.pill_x.x,
            cap.y + 8.0,
            self.settings.pill_w.x,
            64.0,
            32.0,
        );
        self.g.fill_rr(pill, white(1.0));
        let names: Vec<&str> = self.settings.tabs.iter().map(|t| t.0).collect();
        for (i, (x, w)) in tabs.iter().enumerate() {
            let under = ((pill.x + pill.w).min(x + w) - pill.x.max(*x)).max(0.0) / w;
            let c = cards::mix(white(0.72), black(1.0), under);
            self.t
                .draw_center(&mut self.g, names[i], TAB, x + w / 2.0, cap.y + 20.0, c);
        }

        // Cards, fading out toward the bottom and under the tabs.
        let rects = self.settings_rects(false);
        let tab = self.settings.tab;
        let f = self.settings.focus[tab];
        let cards = std::mem::take(&mut self.settings.tabs[tab].1);
        self.g.alpha = base * self.settings.fade.eased();
        self.g.vmask = Some((852.0, 1052.0));
        // The column is cut off under the tabs, as in the design.
        self.g.clip(Some((0.0, 212.0, W, 1080.0 - 212.0)));
        for (i, c) in cards.iter().enumerate() {
            let mut r = rects[i];
            if r.y > 1080.0 || r.y + r.h < 150.0 {
                continue;
            }
            let on = i == f;
            if on {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            self.card_draw(c, r, on, false);
        }
        self.g.vmask = None;
        self.g.clip(None);
        self.draw_ring();
        self.g.alpha = base;

        let hints: Vec<(&str, &str)> = match cards.get(f) {
            Some(c) if c.adjusts() => vec![(LR, "Adjust"), ("B", "Back")],
            Some(c) => match c.a_hint() {
                Some(a) => vec![("B", "Back"), ("A", a)],
                None => vec![("B", "Back")],
            },
            None => vec![("B", "Back")],
        };
        self.settings.tabs[tab].1 = cards;
        self.hints(&hints);
    }

    /// A small shoulder-button chip: L1, R1.
    pub(super) fn chip(&mut self, x: f32, cy: f32, label: &str, w: f32) {
        self.g
            .fill_rr(RR::new(x, cy - 20.0, w, 40.0, 20.0), white(0.14));
        self.t
            .draw_center(&mut self.g, label, CHIP, x + w / 2.0, cy - 20.0, white(0.8));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_zone_but_utc_has_a_country() {
        for z in ZONES {
            assert_eq!(z.2.is_empty(), z.0 == "UTC", "{}", z.0);
        }
        assert_eq!(country("Europe/Paris"), Some("FR"));
        assert_eq!(country("Etc/UTC"), None);
        assert_eq!(country("Mars/Olympus"), None);
        assert_eq!(ZONES[zone_index(Some("Asia/Tokyo"))].0, "Tokyo");
        assert_eq!(ZONES[zone_index(Some("Nowhere"))].0, "UTC");
    }
}
