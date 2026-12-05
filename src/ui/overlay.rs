//! What opens over a screen: option sheets, the Wi-Fi keyboard and the low battery dialog.
//! The screen behind drops to 40% and the one ring moves onto the sheet.

use super::cards::{tops, Card, Id, Kind, Outcome, CORAL};
use super::keys::Keys;
use super::{App, Screen, LR};
use crate::gfx::{black, hex, white, RR, W};
use crate::input::{Button, Press};
use crate::model::{Shelf, Sort};
use crate::text::{self, Style};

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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SheetFor {
    Library,
    Game(usize),
    Power,
}

pub struct Sheet {
    pub what: SheetFor,
    pub title: String,
    pub cards: Vec<Card>,
    pub focus: usize,
}

pub struct Alert {
    focus: usize,
    in_game: bool,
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

    fn sheet_open(&mut self, what: SheetFor, title: &str, cards: Vec<Card>) {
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
        let mut cards = vec![
            Card::choice(Id::Sort, "Sort by", &["Title", "Year", "Most played"], sort),
            Card::switch(Id::FavOnly, "Favorites only", self.m.fav_only),
        ];
        if let Shelf::Console(_) = shelf {
            cards.push(Card::link(Id::HideConsole, "Hide from Home", ""));
        }
        let name = self.m.shelf_name(shelf).to_string();
        self.sheet_open(SheetFor::Library, &name, cards);
    }

    /// Detail More: load state, change disc, core, hide, delete.
    pub(super) fn game_sheet(&mut self, g: usize) {
        let n = self.m.saves_newest(g).len();
        let saves = match n {
            0 => "No saves".to_string(),
            1 => "1 save".to_string(),
            n => format!("{} saves", n),
        };
        let core = match self.m.consoles[self.m.games[g].console].id {
            "ps1" => "Beetle PSX",
            "n64" => "Mupen64Plus",
            "snes" => "Snes9x",
            "gba" | "gb" => "mGBA",
            "genesis" => "Genesis Plus GX",
            _ => "Mesen",
        };
        let cards = vec![
            Card::link(Id::LoadState, "Load state", &saves),
            Card::link(Id::Disc, "Change disc", "Disc 1"),
            Card::link(Id::Core, "Core", core),
            Card::link(Id::HideGame, "Hide game", ""),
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

    pub(super) fn alert_open(&mut self) {
        let in_game = matches!(self.screen, Screen::Game | Screen::Quick) && self.play.game.is_some();
        self.overlay_show(Overlay::Alert(Alert { focus: 0, in_game }));
    }

    pub(super) fn overlay_press(&mut self, p: Press) {
        match &mut self.ov {
            Some(Overlay::Keys(_)) => self.keys_press(p),
            Some(Overlay::Alert(a)) => match p.b {
                Button::Up if a.focus > 0 => a.focus = 0,
                Button::Down if a.focus == 0 => a.focus = 1,
                Button::Up | Button::Down | Button::Left | Button::Right => {
                    if !p.repeat {
                        self.bump(p.b)
                    }
                }
                Button::A if !p.repeat => {
                    let sleep = a.focus == 0;
                    self.overlay_close();
                    if sleep {
                        self.sleep();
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
                            Kind::Choice { i, .. } => (*i, false),
                            Kind::Switch { on, .. } => (0, *on),
                            _ => (0, false),
                        };
                        match out {
                            Outcome::Changed => self.sheet_changed(id, i, on),
                            Outcome::Activate => self.sheet_activate(id, what),
                            Outcome::Bump(b) => self.bump(b),
                            Outcome::None => {}
                        }
                    }
                    _ => {}
                }
            }
            None => {}
        }
    }

    fn sheet_changed(&mut self, id: Id, i: usize, on: bool) {
        match id {
            Id::Sort => {
                self.m.sort = [Sort::Title, Sort::Year, Sort::Played][i];
                self.lib_reload();
            }
            Id::FavOnly => {
                self.m.fav_only = on;
                self.lib_reload();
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
                self.restart();
            }
            Id::PowerOff => self.quit = true,
            Id::LoadState => {
                if let SheetFor::Game(g) = what {
                    if self.m.saves_newest(g).is_empty() {
                        self.toast("No saves yet");
                    } else {
                        self.toast("Start the game, then press Home");
                    }
                }
            }
            Id::Disc => self.toast("This game has one disc"),
            Id::Core => self.toast("Only one core is installed"),
            _ => self.toast("That isn’t built yet"),
        }
    }

    /// Back to the splash, as after a restart.
    fn restart(&mut self) {
        self.play.game = None;
        self.go(super::Screen::Home);
        self.home_enter(true);
        self.splash_start();
    }

    pub(super) fn overlay_update(&mut self) {
        match &self.ov {
            Some(Overlay::Keys(_)) => self.keys_update(),
            Some(Overlay::Alert(a)) => {
                let (_, b) = alert_rects();
                self.lifts.focus(Some(60_000 + a.focus as u32));
                self.ring_target = Some(b[a.focus].scaled(1.03));
            }
            Some(Overlay::Sheet(s)) => {
                let (_, rects) = s.layout();
                self.lifts.focus(None);
                self.ring_target = rects.get(s.focus).copied();
            }
            None => {}
        }
    }

    pub(super) fn overlay_step(&mut self, dt: f32) -> bool {
        let now = self.now;
        let mut busy = self.keys_step();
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
        let labels = if a.in_game {
            ["Save & Sleep", "Keep Playing"]
        } else {
            ["Sleep", "Keep Going"]
        };
        for i in 0..2 {
            let lift = 1.0 + 0.03 * self.lifts.get(60_000 + i as u32);
            let mut r = b[i].moved(0.0, rise).scaled(lift);
            if i == a.focus {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            let fg = if i == 0 {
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
