//! Cards: the rows of Settings and of option sheets. One column, 1240 wide in Settings.

use super::App;
use crate::anim::{Fade, Spring, SNAP};
use crate::art::Icon;
use crate::gfx::{black, hex, white, Col, RR};
use crate::input::{Button, Press};
use crate::text::{self, Style};
use std::time::{Duration, Instant};

pub const PAD_X: f32 = 36.0;
pub const GAP: f32 = 20.0;
pub const AMBER: u32 = 0xFFB547;
pub const CORAL: u32 = 0xFF6A5C;

const SEG: Style = Style {
    size: 28.0,
    line: 36.0,
    weight: 700,
    track: 0.0,
};
const SEG_OFF: Style = Style {
    size: 28.0,
    line: 36.0,
    weight: 600,
    track: 0.0,
};

/// What a card does. Each screen matches on it when A is pressed or a value changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Id {
    Brightness,
    Dim,
    Sleep,
    BatteryPct,
    /// Solid surfaces, no blur (`App::saver`).
    ReduceTransparency,
    Volume,
    WifiOn,
    /// A network in the Wi-Fi tab, by its place in the list.
    Net(u8),
    /// A Bluetooth device, by its place in the list.
    Dev(u8),
    BtOn,
    BtDisconnect,
    BtForget,
    JoinOther,
    /// Something only shown: a status, a version.
    Info,
    IpAddress,
    Forget,
    StickFocus,
    DeadZone,
    Vibration,
    Performance,
    Fan,
    BoxArt,
    /// Get videos, in the Videos sheet.
    Videos,
    /// Opens the Videos sheet: Get videos and the ScreenScraper account.
    VideosSheet,
    Files,
    /// The ScreenScraper account and developer id, for videos.
    SsAccount,
    SsDev,
    Rescan,
    ConsoleNames,
    TimeZone,
    Clock24,
    /// Opens the Date and time sheet: time zone, 24-hour clock, and the clock by hand.
    DateTime,
    /// Opens the About sheet: version, commit, Linux kernel.
    About,
    SetDate,
    SetHour,
    SetMinute,
    /// Opens the sheet with the address and QR code for sending games from a phone or PC.
    AddGames,
    /// Software update: checks, then downloads and installs, then restarts.
    Update,
    Sort,
    FavOnly,
    Core,
    DeleteGame,
    PowerSleep,
    PowerRestart,
    PowerOff,
}

pub enum Kind {
    /// 0 to 100 in steps of 5; Left and Right adjust, repeating when held.
    Slider { v: u8, icon: Icon },
    /// Two to four options in a segmented pill; Left and Right slide the white pill.
    Choice {
        opts: Vec<&'static str>,
        i: usize,
        pill: Spring,
    },
    /// A flips it: the knob moves on snap, the track turns amber in 120 ms.
    Switch { on: bool, knob: Spring, amber: Fade },
    /// One of a long list, shown on the right; Left and Right step through it.
    Pick { opts: Vec<&'static str>, i: usize },
    /// A value worked out by the screen (a date, an hour); Left and Right ask it to step.
    Step { value: String },
    /// Only shown: the value on the right, or a spinner while `busy`.
    Info { value: String, busy: bool },
    /// Something that takes a while (an update): its state on the right, a spinner, or a
    /// progress bar; A does `a`, when there is one.
    Task {
        value: String,
        busy: bool,
        progress: Option<f32>,
        a: Option<&'static str>,
    },
    /// A opens something; the value sits on the right with a chevron.
    Link { value: String },
    /// A runs it: a spinner takes the right edge, then the result.
    Action {
        result: String,
        until: Option<Instant>,
        done: String,
    },
    /// A Wi-Fi network: its signal as 1 to 3 bars.
    Net {
        secure: bool,
        joined: bool,
        saved: bool,
        joining: bool,
        bars: u8,
    },
}

pub struct Card {
    pub id: Id,
    pub label: String,
    pub kind: Kind,
    pub danger: bool,
}

/// What a press did to a card, for the screen to act on.
pub enum Outcome {
    None,
    /// The value changed (slider, choice, switch, theme).
    Changed,
    /// A on a link, network or action.
    Activate,
    /// Pushed past an end.
    Bump(Button),
    /// Left (-1) or Right (+1) on a `Kind::Step` card.
    Step(i32),
}

impl Card {
    pub fn slider(id: Id, label: &str, v: u8, icon: Icon) -> Card {
        Card::new(id, label, Kind::Slider { v, icon })
    }

    pub fn choice(id: Id, label: &str, opts: &[&'static str], i: usize) -> Card {
        Card::new(
            id,
            label,
            Kind::Choice {
                opts: opts.to_vec(),
                i,
                pill: Spring::px(i as f32, SNAP),
            },
        )
    }

    pub fn switch(id: Id, label: &str, on: bool) -> Card {
        let v = if on { 1.0 } else { 0.0 };
        Card::new(
            id,
            label,
            Kind::Switch {
                on,
                knob: Spring::unit(v, SNAP),
                amber: Fade::new(v, 120.0, 120.0),
            },
        )
    }

    pub fn link(id: Id, label: &str, value: &str) -> Card {
        Card::new(
            id,
            label,
            Kind::Link {
                value: value.to_string(),
            },
        )
    }

    pub fn action(id: Id, label: &str, done: &str) -> Card {
        Card::new(
            id,
            label,
            Kind::Action {
                result: String::new(),
                until: None,
                done: done.to_string(),
            },
        )
    }

    pub fn pick(id: Id, label: &str, opts: &[&'static str], i: usize) -> Card {
        Card::new(
            id,
            label,
            Kind::Pick {
                opts: opts.to_vec(),
                i: i.min(opts.len().saturating_sub(1)),
            },
        )
    }

    pub fn stepper(id: Id, label: &str, value: &str) -> Card {
        Card::new(
            id,
            label,
            Kind::Step {
                value: value.to_string(),
            },
        )
    }

    pub fn task(id: Id, label: &str) -> Card {
        Card::new(
            id,
            label,
            Kind::Task {
                value: String::new(),
                busy: false,
                progress: None,
                a: None,
            },
        )
    }

    /// An info card with the busy spinner, for "Starting Wi-Fi" and the like.
    pub fn waiting(label: &str) -> Card {
        Card::new(
            Id::Info,
            label,
            Kind::Info {
                value: String::new(),
                busy: true,
            },
        )
    }

    pub fn info(id: Id, label: &str, value: &str) -> Card {
        Card::new(
            id,
            label,
            Kind::Info {
                value: value.to_string(),
                busy: false,
            },
        )
    }

    pub fn new(id: Id, label: &str, kind: Kind) -> Card {
        Card {
            id,
            label: label.to_string(),
            kind,
            danger: false,
        }
    }

    pub fn danger(mut self) -> Card {
        self.danger = true;
        self
    }

    pub fn height(&self) -> f32 {
        match self.kind {
            Kind::Slider { .. } => 180.0,
            Kind::Choice { .. } => 188.0,
            _ => 112.0,
        }
    }

    /// Left and Right move a value; they bump at the ends and on cards without one.
    pub fn press(&mut self, p: Press, now: Instant) -> Outcome {
        let dir: i32 = match p.b {
            Button::Left => -1,
            Button::Right => 1,
            _ => 0,
        };
        match (&mut self.kind, p.b) {
            (Kind::Slider { v, .. }, Button::Left | Button::Right) => {
                let n = (*v as i32 + 5 * dir).clamp(0, 100) as u8;
                if n == *v {
                    return if p.repeat { Outcome::None } else { Outcome::Bump(p.b) };
                }
                *v = n;
                Outcome::Changed
            }
            (Kind::Choice { opts, i, pill }, Button::Left | Button::Right) => {
                let n = *i as i32 + dir;
                if n < 0 || n >= opts.len() as i32 {
                    return if p.repeat { Outcome::None } else { Outcome::Bump(p.b) };
                }
                *i = n as usize;
                pill.set(*i as f32);
                Outcome::Changed
            }
            (Kind::Pick { opts, i }, Button::Left | Button::Right) => {
                let n = *i as i32 + dir;
                if n < 0 || n >= opts.len() as i32 {
                    return if p.repeat { Outcome::None } else { Outcome::Bump(p.b) };
                }
                *i = n as usize;
                Outcome::Changed
            }
            (Kind::Step { .. }, Button::Left | Button::Right) => Outcome::Step(dir),
            (_, Button::Left | Button::Right) => {
                if p.repeat {
                    Outcome::None
                } else {
                    Outcome::Bump(p.b)
                }
            }
            (Kind::Switch { on, knob, amber }, Button::A) if !p.repeat => {
                *on = !*on;
                knob.set(if *on { 1.0 } else { 0.0 });
                amber.set(*on);
                Outcome::Changed
            }
            (Kind::Action { until, .. }, Button::A) if !p.repeat => {
                if until.is_none() {
                    *until = Some(now + Duration::from_millis(1400));
                }
                Outcome::Activate
            }
            (Kind::Link { .. } | Kind::Net { .. }, Button::A) if !p.repeat => Outcome::Activate,
            (Kind::Task { a: Some(_), .. }, Button::A) if !p.repeat => Outcome::Activate,
            _ => Outcome::None,
        }
    }

    /// Animations; finishing actions show their result.
    pub fn step(&mut self, dt: f32, now: Instant) -> bool {
        match &mut self.kind {
            Kind::Choice { pill, .. } => pill.step(dt),
            Kind::Switch { knob, amber, .. } => knob.step(dt) | amber.step(dt),
            Kind::Info { busy: true, .. }
            | Kind::Net { joining: true, .. }
            | Kind::Task { busy: true, .. } => true,
            Kind::Action {
                result,
                until,
                done,
            } => match *until {
                Some(t) if now >= t => {
                    *result = done.clone();
                    *until = None;
                    true
                }
                Some(_) => true,
                None => false,
            },
            _ => false,
        }
    }

    pub fn value(&self) -> Option<u8> {
        match self.kind {
            Kind::Slider { v, .. } => Some(v),
            _ => None,
        }
    }

    pub fn is_on(&self) -> bool {
        matches!(self.kind, Kind::Switch { on: true, .. })
    }

    pub fn adjusts(&self) -> bool {
        matches!(
            self.kind,
            Kind::Slider { .. } | Kind::Choice { .. } | Kind::Pick { .. } | Kind::Step { .. }
        )
    }

    /// The A hint for this card, if A does anything.
    pub fn a_hint(&self) -> Option<&'static str> {
        match &self.kind {
            Kind::Switch { on, .. } => Some(if *on { "Turn off" } else { "Turn on" }),
            Kind::Link { .. } => Some("Open"),
            Kind::Net { joining: true, .. } => None,
            Kind::Net { joined: false, .. } => Some("Join"),
            Kind::Net { joined: true, .. } => Some("Open"),
            Kind::Action { .. } => Some("Select"),
            Kind::Task { a, .. } => *a,
            _ => None,
        }
    }
}

/// Tops of each card in a column starting at `y0`.
pub fn tops(cards: &[Card], y0: f32) -> Vec<f32> {
    let mut y = y0;
    cards
        .iter()
        .map(|c| {
            let t = y;
            y += c.height() + GAP;
            t
        })
        .collect()
}

/// Scroll for a column so the focused card and the one after it are on screen.
pub fn column_scroll(cards: &[Card], y0: f32, f: usize, cur: f32, bottom: f32) -> f32 {
    if cards.is_empty() {
        return 0.0;
    }
    let t = tops(cards, y0);
    let next = (f + 1).min(cards.len() - 1);
    let mut s = cur;
    let need = t[next] + cards[next].height();
    if need - s > bottom {
        s = need - bottom;
    }
    if t[f] - s < y0 {
        s = t[f] - y0;
    }
    s.max(0.0)
}

impl App {
    /// A card's surface: bright glass with the ring's lift when focused, quiet otherwise.
    /// Inside a sheet the quiet surface is a plain tint over the sheet's own frost.
    pub(super) fn card_surface(&mut self, r: RR, on: bool, in_sheet: bool) {
        if on {
            self.glass(r, true);
        } else if in_sheet {
            self.g.fill_rr(
                r,
                if self.saver {
                    hex(0x222226, 1.0)
                } else {
                    white(0.07)
                },
            );
        } else if self.saver {
            self.g.fill_rr(r, hex(0x222226, 1.0));
        } else {
            self.frost(r);
            self.g.fill_rr(r, white(0.08));
        }
    }

    /// Draws one card at `r`: surface, label and control.
    pub(super) fn card_draw(&mut self, c: &Card, r: RR, on: bool, in_sheet: bool) {
        self.card_surface(r, on, in_sheet);
        let x = r.x + PAD_X;
        let right = r.x + r.w - PAD_X;
        let lc = if c.danger { hex(CORAL, 1.0) } else { white(1.0) };
        let top_label = |app: &mut App| {
            app.t
                .draw(&mut app.g, &c.label, text::LABEL, x, r.y + 28.0, lc);
        };
        let mid = r.cy() - 20.0;
        match &c.kind {
            Kind::Slider { v, icon } => {
                top_label(self);
                let track = RR::new(x, r.y + 88.0, r.w - 2.0 * PAD_X, 64.0, 32.0);
                self.g.fill_rr(track, white(0.14));
                self.g.bar_fill(track, *v as f32 / 100.0, white(1.0));
                self.icon(*icon, track.x + 22.0, track.cy() - 14.0, 28.0, black(1.0));
                self.icon(
                    *icon,
                    track.x + track.w - 20.0 - 36.0,
                    track.cy() - 18.0,
                    36.0,
                    white(0.6),
                );
            }
            Kind::Choice { opts, i, pill } => {
                top_label(self);
                let seg = RR::new(x, r.y + 88.0, r.w - 2.0 * PAD_X, 72.0, 36.0);
                self.g.fill_rr(seg, white(0.10));
                let cw = (seg.w - 12.0) / opts.len() as f32;
                let px = seg.x + 6.0 + pill.x * cw;
                self.g
                    .fill_rr(RR::new(px, seg.y + 6.0, cw, 60.0, 30.0), white(1.0));
                for (k, o) in opts.iter().enumerate() {
                    let cx = seg.x + 6.0 + (k as f32 + 0.5) * cw;
                    // Text turns black as the pill passes under it.
                    let under = (1.0 - (pill.x - k as f32).abs()).clamp(0.0, 1.0);
                    let col = mix(white(0.72), black(1.0), under);
                    let st = if k == *i { SEG } else { SEG_OFF };
                    self.t
                        .draw_center(&mut self.g, o, st, cx, seg.cy() - 18.0, col);
                }
            }
            Kind::Switch { knob, amber, .. } => {
                self.t.draw(&mut self.g, &c.label, text::LABEL, x, mid, lc);
                let tr = RR::new(right - 92.0, r.cy() - 28.0, 92.0, 56.0, 28.0);
                let e = amber.eased();
                self.g
                    .fill_rr(tr, mix(white(0.22), hex(AMBER, 1.0), e));
                let k = RR::new(tr.x + 4.0 + 36.0 * knob.x, tr.y + 4.0, 48.0, 48.0, 24.0);
                self.g.fill_rr(k, mix(white(0.72), white(1.0), e));
            }
            Kind::Pick { opts, i } => {
                self.t.draw(&mut self.g, &c.label, text::LABEL, x, mid, lc);
                self.icon(Icon::LeftRight, right - 32.0, r.cy() - 16.0, 32.0, white(0.5));
                let v = opts.get(*i).copied().unwrap_or("");
                self.t
                    .draw_right(&mut self.g, v, text::META, right - 32.0 - 12.0, mid, white(0.72));
            }
            Kind::Step { value } => {
                self.t.draw(&mut self.g, &c.label, text::LABEL, x, mid, lc);
                self.icon(Icon::LeftRight, right - 32.0, r.cy() - 16.0, 32.0, white(0.5));
                self.t.draw_right(
                    &mut self.g,
                    value,
                    text::META,
                    right - 32.0 - 12.0,
                    mid,
                    white(0.72),
                );
            }
            Kind::Info { value, busy } => {
                self.t.draw(&mut self.g, &c.label, text::LABEL, x, mid, lc);
                if *busy {
                    let spin = self.secs();
                    self.spinner(right - 20.0, r.cy(), 20.0, 5.0, spin);
                } else {
                    self.t
                        .draw_right(&mut self.g, value, text::META, right, mid, white(0.72));
                }
            }
            Kind::Task {
                value,
                busy,
                progress,
                ..
            } => {
                self.t.draw(&mut self.g, &c.label, text::LABEL, x, mid, lc);
                if let Some(p) = progress {
                    let track = RR::new(right - 280.0, r.cy() - 6.0, 280.0, 12.0, 6.0);
                    self.g.fill_rr(track, white(0.14));
                    self.g.bar_fill(track, *p, white(1.0));
                    let pct = format!("{}%", (p * 100.0).floor() as u32);
                    self.t.draw_right(
                        &mut self.g,
                        &pct,
                        text::META,
                        track.x - 20.0,
                        mid,
                        white(0.72),
                    );
                } else if *busy {
                    let spin = self.secs();
                    self.spinner(right - 20.0, r.cy(), 20.0, 5.0, spin);
                } else {
                    self.t
                        .draw_right(&mut self.g, value, text::META, right, mid, white(0.72));
                }
            }
            Kind::Link { value } => {
                self.t.draw(&mut self.g, &c.label, text::LABEL, x, mid, lc);
                self.icon(Icon::Chevron, right - 28.0, r.cy() - 14.0, 28.0, white(0.5));
                self.t.draw_right(
                    &mut self.g,
                    value,
                    text::META,
                    right - 28.0 - 12.0,
                    mid,
                    white(0.72),
                );
            }
            Kind::Action { result, until, .. } => {
                self.t.draw(&mut self.g, &c.label, text::LABEL, x, mid, lc);
                if until.is_some() {
                    let spin = self.secs();
                    self.spinner(right - 20.0, r.cy(), 20.0, 5.0, spin);
                } else if !result.is_empty() {
                    self.t
                        .draw_right(&mut self.g, result, text::META, right, mid, white(0.72));
                }
            }
            Kind::Net {
                secure,
                joined,
                saved,
                joining,
                bars,
            } => {
                // Fainter for a weaker signal.
                let a = [0.4, 0.4, 0.7, 1.0][(*bars).min(3) as usize];
                self.icon(Icon::Wifi, x, r.cy() - 16.0, 32.0, white(a));
                self.t
                    .draw(&mut self.g, &c.label, text::LABEL, x + 32.0 + 20.0, mid, lc);
                let mut rx = right;
                if *secure {
                    self.icon(Icon::Lock, rx - 28.0, r.cy() - 14.0, 28.0, white(0.6));
                    rx -= 28.0 + 16.0;
                }
                if *joining {
                    let spin = self.secs();
                    self.spinner(rx - 20.0, r.cy(), 20.0, 5.0, spin);
                } else if *joined {
                    self.icon(Icon::Check, rx - 28.0, r.cy() - 14.0, 28.0, white(1.0));
                    rx -= 28.0 + 12.0;
                    self.t
                        .draw_right(&mut self.g, "Connected", text::META, rx, mid, white(0.72));
                } else if *saved {
                    self.t
                        .draw_right(&mut self.g, "Saved", text::META, rx, mid, white(0.72));
                }
            }
        }
    }

    /// The loading spinner: a quarter ring over an 18% track, one turn per 900 ms.
    pub(super) fn spinner(&mut self, cx: f32, cy: f32, r: f32, w: f32, secs: f32) {
        self.g.arc(cx, cy, r, w, 0.0, 360.0, white(0.18));
        let a0 = -90.0 + (secs / 0.9).fract() * 360.0;
        self.g.arc(cx, cy, r, w, a0, 90.0, white(1.0));
    }
}

pub fn mix(a: Col, b: Col, t: f32) -> Col {
    let t = t.clamp(0.0, 1.0);
    let m = |i: usize| a[i] + (b[i] - a[i]) * t;
    [m(0), m(1), m(2), m(3)]
}
