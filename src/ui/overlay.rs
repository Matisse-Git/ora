//! What opens over a screen: option sheets, the Wi-Fi keyboard, and dialogs (low battery,
//! deleting a game).
//! The screen behind drops to 40% and the one ring moves onto the sheet.

use super::cards::{tops, Card, Id, Kind, Outcome, CORAL};
use super::keys::Keys;
use super::{App, Screen, LR};
use crate::gfx::{black, hex, white, RR, W};
use crate::input::{Button, Press};
use crate::model::Sort;
use crate::text::{self, Style};
use crate::wifi::Cmd;

const COL_X: f32 = 346.0;
const COL_W: f32 = 1228.0;
const TITLE: Style = Style {
    size: 40.0,
    line: 48.0,
    weight: 800,
    track: 0.0,
};
const BTN: Style = Style {
    size: 30.0,
    line: 40.0,
    weight: 800,
    track: 0.0,
};

pub enum Overlay {
    Sheet(Sheet),
    Keys(Keys),
    Alert(Alert),
    AddGames(super::addgames::AddGames),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SheetFor {
    Library,
    Game(usize),
    Power,
    /// The network in `App::net_sheet`.
    Network,
    /// The Bluetooth device in `App::bt_mac`.
    Device,
    /// Date and time: time zone, 24-hour clock, and setting the clock by hand.
    Clock,
    /// Get videos and the ScreenScraper account.
    Videos,
    /// Version, commit, Linux kernel.
    About,
}

pub struct Sheet {
    pub what: SheetFor,
    pub title: String,
    pub cards: Vec<Card>,
    pub focus: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AlertFor {
    Battery,
    Delete(usize),
    /// The network in `App::net_sheet`.
    ForgetNetwork,
    /// The Bluetooth device in `App::bt_mac`.
    ForgetDevice,
}

pub struct Alert {
    what: AlertFor,
    focus: usize,
    in_game: bool,
    /// The game's title, or the network's or device's name, kept: the thing is gone while
    /// the dialog fades out.
    title: String,
}

impl Sheet {
    /// The sheet's top edge and each card's rect, before the rise.
    fn layout(&self) -> (f32, Vec<RR>) {
        let ts = tops(&self.cards, 0.0);
        let body = ts.last().map_or(0.0, |t| t + self.cards.last().unwrap().height());
        let height = 44.0 + 48.0 + 40.0 + body + 140.0;
        let top = 1080.0 - height;
        let rects = ts
            .iter()
            .zip(&self.cards)
            .map(|(y, c)| RR::new(COL_X, top + 132.0 + y, COL_W, c.height(), 28.0))
            .collect();
        (top, rects)
    }
}

fn alert_rects() -> (RR, [RR; 2]) {
    let s = RR::new(600.0, 318.0, 720.0, 444.0, 40.0);
    let b = |i: f32| RR::new(s.x + 56.0, s.y + 220.0 + i * 92.0, 608.0, 76.0, 38.0);
    (s, [b(0.0), b(1.0)])
}

impl App {
    pub(super) fn overlay_show(&mut self, o: Overlay) {
        self.ov = Some(o);
        self.ov_open = true;
        self.ov_vis.set(true);
    }

    pub(super) fn overlay_close(&mut self) {
        self.ov_open = false;
        self.ov_vis.set(false);
    }

    pub(super) fn sheet_open(&mut self, what: SheetFor, title: &str, cards: Vec<Card>) {
        self.overlay_show(Overlay::Sheet(Sheet {
            what,
            title: title.to_string(),
            cards,
            focus: 0,
        }));
    }

    /// Library X: sort, favorites only, hide.
    pub(super) fn lib_sheet(&mut self) {
        let shelf = self.m.shelves()[self.lib.shelf];
        let sort = match self.m.sort {
            Sort::Title => 0,
            Sort::Year => 1,
            Sort::Played => 2,
        };
        let cards = vec![
            Card::choice(Id::Sort, "Sort by", &["Title", "Year", "Most played"], sort),
            Card::switch(Id::FavOnly, "Favorites only", self.m.fav_only),
        ];
        let name = self.m.shelf_name(shelf).to_string();
        self.sheet_open(SheetFor::Library, &name, cards);
    }

    /// Detail More: load state, the emulator, delete.
    pub(super) fn game_sheet(&mut self, g: usize) {
        let n = self.m.saves_newest(g).len();
        let saves = match n {
            0 => "No saves".to_string(),
            1 => "1 save".to_string(),
            n => format!("{} saves", n),
        };
        let core = super::play::core_title(self.m.consoles[self.m.games[g].console].id);
        let cards = vec![
            Card::link(Id::LoadState, "Load state", &saves),
            Card::info(Id::Core, "Emulator", core),
            Card::link(Id::DeleteGame, "Delete game", "").danger(),
        ];
        let title = self.m.games[g].title.clone();
        self.sheet_open(SheetFor::Game(g), &title, cards);
    }

    /// Home's Power button.
    pub(super) fn power_sheet(&mut self) {
        let cards = vec![
            Card::link(Id::PowerSleep, "Sleep", ""),
            Card::link(Id::PowerRestart, "Restart", ""),
            Card::link(Id::PowerOff, "Turn off", ""),
        ];
        self.sheet_open(SheetFor::Power, "Power", cards);
    }

    /// A network that is in use: its address, and Forget.
    pub(super) fn network_sheet(&mut self, ssid: &str) {
        self.net_sheet = ssid.to_string();
        let ip = self.net.ip.clone().unwrap_or_default();
        let cards = vec![
            Card::info(Id::IpAddress, "IP address", &ip),
            Card::link(Id::Forget, "Forget this network", "").danger(),
        ];
        self.sheet_open(SheetFor::Network, ssid, cards);
    }

    /// The low battery dialog.
    pub(super) fn alert_open(&mut self) {
        let in_game = matches!(self.screen, Screen::Game | Screen::Quick) && self.play.game.is_some();
        self.overlay_show(Overlay::Alert(Alert {
            what: AlertFor::Battery,
            focus: 0,
            in_game,
            title: String::new(),
        }));
    }

    /// Asks before deleting a game or forgetting a network or device. Cancel has the focus.
    fn alert_ask(&mut self, what: AlertFor, title: String) {
        self.overlay_show(Overlay::Alert(Alert {
            what,
            focus: 1,
            in_game: false,
            title,
        }));
    }

    /// Deletes game `g`'s files and rescans; Home shows what's left.
    fn delete_game(&mut self, g: usize) {
        let title = self.m.games[g].title.clone();
        if self.m.games[g].path.is_none() {
            self.toast("Made-up games can't be deleted");
            return;
        }
        match self.m.delete_files(g) {
            Ok(()) => {
                self.library_reload();
                self.go(Screen::Home);
                self.home_enter(false);
                self.toast(&format!("Deleted {title}"));
            }
            Err(e) => {
                eprintln!("ora: can't delete {title}: {e}");
                self.toast("Couldn't delete it");
            }
        }
    }

    pub(super) fn overlay_press(&mut self, p: Press) {
        match &mut self.ov {
            Some(Overlay::Keys(_)) => self.keys_press(p),
            Some(Overlay::AddGames(_)) => self.add_games_press(p),
            Some(Overlay::Alert(a)) => match p.b {
                Button::Up if a.focus > 0 => a.focus = 0,
                Button::Down if a.focus == 0 => a.focus = 1,
                Button::Up | Button::Down | Button::Left | Button::Right => {
                    if !p.repeat {
                        self.bump(p.b)
                    }
                }
                Button::A if !p.repeat => {
                    let (what, first) = (a.what, a.focus == 0);
                    self.overlay_close();
                    match what {
                        AlertFor::Battery if first => self.sleep(),
                        AlertFor::Delete(g) if first => self.delete_game(g),
                        AlertFor::ForgetNetwork if first => {
                            let ssid = self.net_sheet.clone();
                            self.wifi.send(Cmd::Forget(ssid.clone()));
                            self.toast(&format!("Forgot {ssid}"));
                        }
                        AlertFor::ForgetDevice if first => {
                            self.bt.send(crate::bt::Cmd::Forget(self.bt_mac.clone()))
                        }
                        _ => {}
                    }
                }
                Button::B | Button::Home if !p.repeat => self.overlay_close(),
                _ => {}
            },
            Some(Overlay::Sheet(s)) => {
                let n = s.cards.len();
                match p.b {
                    Button::Up | Button::Down => {
                        let next = if p.b == Button::Up {
                            s.focus.checked_sub(1)
                        } else {
                            Some(s.focus + 1).filter(|&i| i < n)
                        };
                        match next {
                            Some(i) => s.focus = i,
                            None => {
                                if !p.repeat {
                                    self.bump(p.b)
                                }
                            }
                        }
                    }
                    Button::B | Button::Home | Button::X if !p.repeat => self.overlay_close(),
                    Button::Left | Button::Right | Button::A => {
                        let now = self.now;
                        let f = s.focus;
                        let out = s.cards[f].press(p, now);
                        let (id, what) = (s.cards[f].id, s.what);
                        let (i, on) = match &s.cards[f].kind {
                            Kind::Choice { i, .. } | Kind::Pick { i, .. } => (*i, false),
                            Kind::Switch { on, .. } => (0, *on),
                            _ => (0, false),
                        };
                        match out {
                            Outcome::Changed => self.sheet_changed(id, i, on),
                            Outcome::Activate => self.sheet_activate(id, what),
                            Outcome::Bump(b) => self.bump(b),
                            Outcome::Step(d) => self.sheet_step(id, d),
                            Outcome::None => {}
                        }
                    }
                    _ => {}
                }
            }
            None => {}
        }
    }

    /// Date and time: the cards, as the clock and its settings are now.
    fn clock_cards(&self) -> Vec<Card> {
        let now = crate::platform::now();
        let hour = if self.settings.clock24() {
            now.format("%H").to_string()
        } else {
            now.format("%-I %p").to_string()
        };
        let zones = super::settings::ZONES;
        let tz = self.settings.time_zone();
        let cities: Vec<&'static str> = zones.iter().map(|z| z.0).collect();
        let zone = zones.iter().position(|z| z.1 == tz).unwrap_or(0);
        vec![
            Card::pick(Id::TimeZone, "Time zone", &cities, zone),
            Card::switch(Id::Clock24, "24-hour clock", self.settings.clock24()),
            Card::stepper(Id::SetDate, "Date", &now.format("%a %-d %b %Y").to_string()),
            Card::stepper(Id::SetHour, "Hour", &hour),
            Card::stepper(Id::SetMinute, "Minute", &now.format("%M").to_string()),
        ]
    }

    pub(super) fn clock_sheet(&mut self) {
        let cards = self.clock_cards();
        self.sheet_open(SheetFor::Clock, "Date and time", cards);
    }

    /// Videos: Get videos, then the ScreenScraper account it needs. Copies of the cards kept
    /// in Settings, refreshed as they change.
    pub(super) fn videos_sheet(&mut self) {
        let cards = vec![
            Card::task(Id::Videos, "Get videos"),
            Card::link(Id::SsAccount, "ScreenScraper login", ""),
            Card::link(Id::SsDev, "ScreenScraper developer key", ""),
        ];
        self.sheet_open(SheetFor::Videos, "Videos", cards);
        self.videos_sheet_refresh();
    }

    /// The Videos sheet's values, from the cards Settings keeps up to date.
    fn videos_sheet_refresh(&mut self) {
        let Some(Overlay::Sheet(s)) = &mut self.ov else {
            return;
        };
        if s.what != SheetFor::Videos {
            return;
        }
        for c in s.cards.iter_mut() {
            match (&mut c.kind, self.settings.find(c.id).map(|f| &f.kind)) {
                (
                    Kind::Task { value, busy, progress, a },
                    Some(Kind::Task { value: v, busy: b, progress: p, a: x }),
                ) => {
                    value.clone_from(v);
                    (*busy, *progress, *a) = (*b, *p, *x);
                }
                (Kind::Link { value }, Some(Kind::Link { value: v })) => value.clone_from(v),
                _ => {}
            }
        }
    }

    /// About: which ora this is.
    pub(super) fn about_sheet(&mut self) {
        let (version, commit) = super::settings::version_text();
        let mut cards = vec![Card::info(Id::Info, "Version", &version)];
        if !commit.is_empty() {
            cards.push(Card::info(Id::Info, "Commit", &commit));
        }
        let kernel = crate::platform::kernel();
        if !kernel.is_empty() {
            cards.push(Card::info(Id::Info, "Linux kernel", &kernel));
        }
        self.sheet_open(SheetFor::About, "About", cards);
    }

    /// Left and Right on the date and time: moves the clock by a day, an hour or a minute.
    fn sheet_step(&mut self, id: Id, d: i32) {
        let unit = match id {
            Id::SetDate => 86_400,
            Id::SetHour => 3_600,
            Id::SetMinute => 60,
            _ => return,
        };
        crate::platform::adjust_time(unit * d as i64);
        self.clock = self.clock_text();
        self.clock_sheet_refresh();
    }

    /// Keeps the date and time sheet's values in step with the clock.
    fn clock_sheet_refresh(&mut self) {
        let fresh = self.clock_cards();
        if let Some(Overlay::Sheet(s)) = &mut self.ov {
            if s.what != SheetFor::Clock {
                return;
            }
            for (c, f) in s.cards.iter_mut().zip(fresh) {
                if let (Kind::Step { value }, Kind::Step { value: v }) = (&mut c.kind, f.kind) {
                    *value = v;
                }
            }
        }
    }

    fn sheet_changed(&mut self, id: Id, i: usize, on: bool) {
        match id {
            Id::TimeZone | Id::Clock24 => {
                self.settings.set_from_sheet(id, i, on);
                self.settings_changed(id);
                self.clock_sheet_refresh();
            }
            Id::Sort => {
                self.m.sort = [Sort::Title, Sort::Year, Sort::Played][i];
                self.lib_reload();
                self.library_conf();
            }
            Id::FavOnly => {
                self.m.fav_only = on;
                self.lib_reload();
                self.library_conf();
            }
            _ => {}
        }
    }

    fn sheet_activate(&mut self, id: Id, what: SheetFor) {
        match id {
            Id::PowerSleep => {
                self.overlay_close();
                self.sleep();
            }
            Id::PowerRestart => {
                self.overlay_close();
                if cfg!(target_os = "linux") {
                    self.shut_down(true);
                } else {
                    self.restart();
                }
            }
            Id::PowerOff => self.shut_down(false),
            Id::BtDisconnect => {
                self.bt.send(crate::bt::Cmd::Disconnect(self.bt_mac.clone()));
                self.overlay_close();
            }
            Id::BtForget => {
                let name = self
                    .bt_st
                    .devices
                    .iter()
                    .find(|d| d.mac == self.bt_mac)
                    .map_or_else(String::new, |d| d.name.clone());
                self.alert_ask(AlertFor::ForgetDevice, name);
            }
            Id::Forget => self.alert_ask(AlertFor::ForgetNetwork, self.net_sheet.clone()),
            Id::Videos => self.clips_start(true),
            Id::SsAccount => self.clips_edit(false),
            Id::SsDev => self.clips_edit(true),
            Id::DeleteGame => {
                if let SheetFor::Game(g) = what {
                    self.alert_ask(AlertFor::Delete(g), self.m.games[g].title.clone());
                }
            }
            Id::LoadState => {
                if let SheetFor::Game(g) = what {
                    if self.m.saves_newest(g).is_empty() {
                        self.toast("No saves yet");
                    } else {
                        self.toast("Start the game, then press Home");
                    }
                }
            }
            _ => {}
        }
    }

    /// Back to the splash, as after a restart.
    fn restart(&mut self) {
        self.play.game = None;
        self.go(super::Screen::Home);
        self.home_enter(true);
        self.splash_start();
    }

    /// A tap on a sheet or dialog: focuses what is under it. Some(true) if that already
    /// had the focus. The keyboard types at once.
    pub(super) fn overlay_tap(&mut self, x: f32, y: f32) -> Option<bool> {
        match &mut self.ov {
            Some(Overlay::Keys(_)) => self.keys_tap(x, y),
            Some(Overlay::Alert(a)) => {
                let (_, b) = alert_rects();
                let i = b.iter().position(|r| r.contains(x, y))?;
                let was = a.focus == i;
                a.focus = i;
                Some(was)
            }
            Some(Overlay::Sheet(s)) => {
                let (_, rects) = s.layout();
                let i = rects.iter().position(|r| r.contains(x, y))?;
                let was = s.focus == i;
                s.focus = i;
                Some(was)
            }
            Some(Overlay::AddGames(_)) | None => None,
        }
    }

    pub(super) fn overlay_update(&mut self) {
        match &self.ov {
            Some(Overlay::Keys(_)) => self.keys_update(),
            Some(Overlay::AddGames(_)) => self.add_games_update(),
            Some(Overlay::Alert(a)) => {
                let (_, b) = alert_rects();
                self.lifts.focus(Some(60_000 + a.focus as u32));
                self.ring_target = Some(b[a.focus].scaled(1.03));
            }
            Some(Overlay::Sheet(s)) => {
                let (_, rects) = s.layout();
                self.lifts.focus(None);
                self.ring_target = rects.get(s.focus).copied();
                match s.what {
                    SheetFor::Clock => self.clock_sheet_refresh(),
                    SheetFor::Videos => self.videos_sheet_refresh(),
                    _ => {}
                }
            }
            None => {}
        }
    }

    pub(super) fn overlay_step(&mut self, dt: f32) -> bool {
        let now = self.now;
        let mut busy = self.keys_step() || self.add_games_step();
        if let Some(Overlay::Sheet(s)) = &mut self.ov {
            for c in s.cards.iter_mut() {
                busy |= c.step(dt, now);
            }
        }
        busy
    }

    pub(super) fn overlay_draw(&mut self) {
        let Some(ov) = self.ov.take() else {
            return;
        };
        let e = self.ov_vis.eased();
        let rise = 24.0 * (1.0 - e);
        let base = self.g.alpha;
        match &ov {
            Overlay::Keys(k) => self.keys_draw(k, rise),
            Overlay::AddGames(a) => self.add_games_draw(a, rise),
            Overlay::Alert(a) => self.alert_draw(a, rise),
            Overlay::Sheet(s) => {
                let (top, rects) = s.layout();
                let top = top + rise;
                self.sheet(RR::new(-2.0, top, W + 4.0, 1080.0 - top + 80.0, 40.0));
                self.t
                    .draw(&mut self.g, &s.title, TITLE, COL_X, top + 44.0, white(1.0));
                for (i, c) in s.cards.iter().enumerate() {
                    let mut r = rects[i].moved(0.0, rise);
                    let on = i == s.focus && self.ov_open;
                    if on {
                        r = r.moved(self.bump_x.x, self.bump_y.x);
                    }
                    self.card_draw(c, r, on, true);
                }
                if self.ov_open {
                    self.draw_ring_now();
                }
                let f = &s.cards[s.focus];
                let hints: Vec<(&str, &str)> = if f.adjusts() {
                    vec![(LR, "Adjust"), ("B", "Close")]
                } else {
                    match f.a_hint() {
                        Some(a) => vec![("B", "Close"), ("A", a)],
                        None => vec![("B", "Close")],
                    }
                };
                self.hints(&hints);
            }
        }
        self.g.alpha = base;
        if self.ov.is_none() {
            self.ov = Some(ov);
        }
    }

    fn alert_draw(&mut self, a: &Alert, rise: f32) {
        let base = self.g.alpha;
        // Over a game, it pauses and frosts: the blurred frame, darkened.
        if a.in_game && !self.saver {
            if let Some(art) = self.play.game.map(|g| self.m.games[g].art) {
                if let Some(t) = self.a.backdrop_tex(art) {
                    self.g.tex_quad(t, 0.0, 0.0, W, 1080.0, white(1.0));
                }
            }
            self.g
                .fill_rr(RR::new(-10.0, -10.0, W + 20.0, 1100.0, 0.0), black(0.42));
        }
        let (s, b) = alert_rects();
        let s = s.moved(0.0, rise);
        self.sheet(s);
        let coral = hex(CORAL, 1.0);
        let labels = match a.what {
            AlertFor::Battery => {
                self.battery_icon(s.cx() - 40.0, s.y + 56.0, 80.0 / 44.0, 5, coral);
                let level = self.battery_level();
                self.t.draw_center(
                    &mut self.g,
                    &format!("Battery {}%", level),
                    text::TITLE_M,
                    s.cx(),
                    s.y + 124.0,
                    white(1.0),
                );
                if a.in_game {
                    ["Save & Sleep", "Keep Playing"]
                } else {
                    ["Sleep", "Keep Going"]
                }
            }
            AlertFor::Delete(_) | AlertFor::ForgetNetwork | AlertFor::ForgetDevice => {
                let (question, yes) = match a.what {
                    AlertFor::ForgetNetwork => ("Forget this network?", "Forget"),
                    AlertFor::ForgetDevice => ("Forget this device?", "Forget"),
                    _ => ("Delete this game?", "Delete"),
                };
                self.t.draw_center(
                    &mut self.g,
                    question,
                    text::TITLE_M,
                    s.cx(),
                    s.y + 64.0,
                    white(1.0),
                );
                self.t.draw_center(
                    &mut self.g,
                    &a.title,
                    text::LABEL,
                    s.cx(),
                    s.y + 136.0,
                    white(0.72),
                );
                [yes, "Cancel"]
            }
        };
        let danger = a.what != AlertFor::Battery;
        for i in 0..2 {
            let lift = 1.0 + 0.03 * self.lifts.get(60_000 + i as u32);
            let mut r = b[i].moved(0.0, rise).scaled(lift);
            if i == a.focus {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            let fg = if i == 0 && danger {
                self.g.fill_rr(r, coral);
                white(1.0)
            } else if i == 0 {
                self.g.fill_rr(r, white(1.0));
                black(1.0)
            } else {
                self.g.fill_rr(r, white(0.12));
                let t0 = r.y;
                self.g.stroke_rr(r, -1.5, 0.0, &|_, y| {
                    white(if y < t0 + 10.0 { 0.2 } else { 0.0 })
                });
                white(1.0)
            };
            self.t
                .draw_center(&mut self.g, labels[i], BTN, r.cx(), r.cy() - 20.0, fg);
        }
        if self.ov_open {
            self.draw_ring_now();
        }
        self.hints(&[("B", "Close"), ("A", "Select")]);
        self.g.alpha = base;
    }
}
