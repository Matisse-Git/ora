//! Settings: six tabs in one capsule, each a column of cards. Changes apply at once.

use super::cards::{self, column_scroll, tops, Card, Id, Kind, Outcome};
use super::{App, From, Screen, EDGE, LR};
use crate::anim::{Fade, Spring, GLIDE, SNAP};
use crate::art::Icon;
use crate::gfx::{black, white, RR, W};
use crate::input::{Button, Press};
use crate::model::Model;
use crate::text::{self, Style};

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

pub struct Network {
    pub name: &'static str,
    pub secure: bool,
}

pub const NETWORKS: [Network; 4] = [
    Network {
        name: "Lantern 5G",
        secure: true,
    },
    Network {
        name: "Lantern",
        secure: true,
    },
    Network {
        name: "Harbor Guest",
        secure: false,
    },
    Network {
        name: "Kestrel",
        secure: true,
    },
];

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
    /// The network ora is on, by index into `NETWORKS`.
    pub joined: Option<usize>,
}

impl SettingsState {
    pub fn new(m: &Model) -> SettingsState {
        let games = format!("{} games", m.games.len());
        let tabs = vec![
            (
                "Display",
                vec![
                    Card::slider(Id::Brightness, "Brightness", 45, Icon::Sun),
                    Card::new(
                        Id::Theme,
                        "Theme",
                        Kind::Theme {
                            i: 0,
                            check: Spring::unit(0.0, SNAP),
                        },
                    ),
                    Card::switch(Id::Warm, "Warm colors at sunset", true),
                    Card::choice(Id::Dim, "Dim screen", &["1 min", "2 min", "5 min", "Never"], 1),
                    Card::choice(Id::Sleep, "Sleep", &["2 min", "5 min", "10 min", "Never"], 1),
                    Card::switch(Id::BatteryPct, "Battery percentage", false),
                ],
            ),
            (
                "Sound",
                vec![
                    Card::slider(Id::Volume, "Volume", 60, Icon::Volume),
                    Card::switch(Id::UiSounds, "Interface sounds", true),
                    Card::switch(Id::Haptics, "Haptics", true),
                    Card::choice(Id::Output, "Output", &["Automatic", "Speaker", "Headphones"], 0),
                    Card::link(Id::Bluetooth, "Pair Bluetooth", ""),
                ],
            ),
            ("Wi-Fi", Vec::new()),
            (
                "Controls",
                vec![
                    Card::switch(Id::StickFocus, "Stick moves focus", true),
                    Card::slider(Id::DeadZone, "Stick dead zone", 15, Icon::Settings),
                    Card::link(Id::ButtonMaps, "Button maps", "Per console"),
                    Card::link(Id::TestButtons, "Test buttons", ""),
                ],
            ),
            (
                "Storage",
                vec![
                    Card::link(Id::Card, "microSD card", "38 GB free of 128 GB"),
                    Card::action(Id::Rescan, "Rescan games", &games),
                    Card::action(Id::BoxArt, "Get box art", "Up to date"),
                    Card::action(Id::ClearCache, "Clear image cache", "Cleared 212 MB"),
                ],
            ),
            (
                "System",
                vec![
                    Card::choice(
                        Id::ConsoleNames,
                        "Console names",
                        &["Americas", "Europe", "Japan"],
                        0,
                    ),
                    Card::link(Id::Language, "Language", "English"),
                    Card::link(Id::DateTime, "Date and time", "Automatic"),
                    Card::action(Id::Update, "Software update", "Up to date"),
                    Card::link(Id::About, "About", "ora 0.1"),
                ],
            ),
        ];
        let n = tabs.len();
        let mut s = SettingsState {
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
            joined: Some(0),
        };
        s.build_wifi(true);
        s
    }

    /// The Wi-Fi tab: the switch, then the networks while it is on.
    pub fn build_wifi(&mut self, on: bool) {
        let mut v = vec![Card::switch(Id::WifiOn, "Wi-Fi", on)];
        if on {
            for (i, n) in NETWORKS.iter().enumerate() {
                v.push(Card::new(
                    Id::Net(i as u8),
                    n.name,
                    Kind::Net {
                        secure: n.secure,
                        joined: self.joined == Some(i),
                    },
                ));
            }
            v.push(Card::link(Id::JoinOther, "Join other network", ""));
        }
        self.tabs[2].1 = v;
        self.focus[2] = self.focus[2].min(self.tabs[2].1.len() - 1);
    }

    pub fn find(&self, id: Id) -> Option<&Card> {
        self.tabs.iter().flat_map(|t| t.1.iter()).find(|c| c.id == id)
    }

    pub fn find_mut(&mut self, id: Id) -> Option<&mut Card> {
        self.tabs
            .iter_mut()
            .flat_map(|t| t.1.iter_mut())
            .find(|c| c.id == id)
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

    pub fn battery_pct(&self) -> bool {
        self.find(Id::BatteryPct).is_some_and(|c| c.is_on())
    }

    pub fn wifi_on(&self) -> bool {
        self.find(Id::WifiOn).is_some_and(|c| c.is_on())
    }
}

impl App {
    pub(super) fn settings_open(&mut self, from: From) {
        self.settings.from = from;
        self.settings.pill_snap = true;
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
                s.tab = next as usize;
                s.focus[s.tab] = 0;
                s.slide.jump(64.0 * dir as f32);
                s.slide.set(0.0);
                s.fade = Fade::new(0.0, 180.0, 120.0);
                s.fade.set(true);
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
                    Outcome::None => {}
                }
            }
            _ => {}
        }
    }

    fn settings_changed(&mut self, id: Id) {
        match id {
            Id::Theme => {
                // Only the dark theme is built; the check slides back.
                if let Some(Card {
                    kind: Kind::Theme { i, check },
                    ..
                }) = self.settings.find_mut(id)
                {
                    if *i == 1 {
                        *i = 0;
                        check.set(0.0);
                        self.toast("The light theme isn’t built yet");
                    }
                }
            }
            Id::WifiOn => {
                let on = self.settings.wifi_on();
                self.settings.build_wifi(on);
                self.settings.focus[2] = 0;
                self.settings_scroll(false);
            }
            _ => {}
        }
    }

    fn settings_activate(&mut self, id: Id) {
        match id {
            Id::Net(i) => {
                let i = i as usize;
                if NETWORKS[i].secure {
                    self.keys_open(i);
                } else {
                    self.wifi_joined(i);
                }
            }
            Id::Rescan | Id::BoxArt | Id::ClearCache | Id::Update => {}
            _ => self.toast("That page isn’t built yet"),
        }
    }

    /// Marks network `i` as the one ora is on.
    pub(super) fn wifi_joined(&mut self, i: usize) {
        self.settings.joined = Some(i);
        let on = self.settings.wifi_on();
        self.settings.build_wifi(on);
        self.toast(&format!("Connected to {}", NETWORKS[i].name));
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

    pub(super) fn settings_update(&mut self) {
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
