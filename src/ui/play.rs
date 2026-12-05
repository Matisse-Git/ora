//! A game, and the quick menu over it.
//!
//! There is no emulator yet, so a "running game" is a stand-in: the game's art, full
//! screen. Everything around it is real: the launch, the loading spinner, the quick menu,
//! save slots and quitting back into Home's first card.

use super::{App, From, Screen};
use crate::anim::{Fade, RectSpring, Spring, BOUNCE, GLIDE};
use crate::art::{ArtSpec, Icon};
use crate::gfx::{black, hex, white, RR, W};
use crate::input::{Button, Press};
use crate::model::{self, Save, SLOTS};
use crate::text::{self, Style};
use super::cards::{Id, AMBER, CORAL};
use super::LR;
use std::time::{Duration, Instant};

const QX: f32 = 1072.0;
const QY: f32 = 212.0;
const COL_W: f32 = 170.0;
const QGAP: f32 = 24.0;
const ROW_H: [f32; 5] = [112.0, 176.0, 96.0, 96.0, 120.0];
/// Each tile's row and column span.
const SPANS: [(usize, usize, usize); 8] = [
    (0, 0, 4),
    (1, 0, 2),
    (1, 2, 4),
    (2, 0, 4),
    (3, 0, 4),
    (4, 0, 2),
    (4, 2, 3),
    (4, 3, 4),
];
const RESUME: usize = 0;
const SAVE: usize = 1;
const LOAD: usize = 2;
const VOLUME: usize = 3;
const BRIGHTNESS: usize = 4;
const SCREEN: usize = 5;
const SETTINGS: usize = 6;
const QUIT: usize = 7;
const MODES: [&str; 3] = ["Pixel perfect", "Fit", "Fill"];

const SHOT: (f32, f32) = (408.0, 306.0);
const SLOT_X: f32 = 96.0;
const SLOT_Y: f32 = 176.0;
const SLOT_GAP: f32 = 32.0;
const SLOT_PITCH_Y: f32 = 306.0 + 14.0 + 36.0 + 40.0;

const BIG: Style = Style {
    size: 34.0,
    line: 40.0,
    weight: 700,
    track: 0.0,
};
const RESUME_ST: Style = Style {
    size: 36.0,
    line: 44.0,
    weight: 800,
    track: 0.0,
};
const SMALL: Style = Style {
    size: 28.0,
    line: 36.0,
    weight: 700,
    track: 0.0,
};
const HEAVY: Style = Style {
    size: 30.0,
    line: 40.0,
    weight: 800,
    track: 0.0,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Slot {
    /// The automatic Resume point, first in Load.
    Resume,
    Used(usize),
    Empty(usize),
}

struct Slots {
    load: bool,
    list: Vec<Slot>,
    focus: usize,
    /// First A on a used slot: "Press A again" until this drains (2 s).
    confirm: Option<Instant>,
    /// Just saved into this slot; back to the menu shortly.
    saved: Option<(usize, Instant)>,
    pop: Spring,
}

pub struct PlayState {
    pub game: Option<usize>,
    back: Screen,
    started: Instant,
    frame: RectSpring,
    loaded: bool,
    loaded_at: Option<Instant>,
    /// The first frame cross-fading in over the dimmed launch frame.
    first: Fade,
    /// How much of the blurred backdrop shows behind the game.
    pub blur: Fade,
    /// The quick menu's frame border and shadow.
    menu: Fade,
    mode: usize,
    focus: usize,
    col: usize,
    grid: Fade,
    grid_at: Option<Instant>,
    slots: Option<Slots>,
    slots_vis: Fade,
    /// The frame flying into Home's first card after Quit.
    fly: Option<(ArtSpec, RectSpring)>,
}

impl PlayState {
    pub fn new() -> PlayState {
        let now = Instant::now();
        PlayState {
            game: None,
            back: Screen::Home,
            started: now,
            frame: RectSpring::new(GLIDE),
            loaded: false,
            loaded_at: None,
            first: Fade::new(0.0, 120.0, 120.0),
            blur: Fade::new(1.0, 180.0, 180.0),
            menu: Fade::new(0.0, 180.0, 180.0),
            mode: 1,
            focus: 0,
            col: 0,
            grid: Fade::new(0.0, 180.0, 120.0),
            grid_at: None,
            slots: None,
            slots_vis: Fade::new(0.0, 180.0, 120.0),
            fly: None,
        }
    }

    pub fn running(&self) -> bool {
        self.game.is_some()
    }

    /// Home opens the menu once the game has drawn, and not in the first 250 ms.
    pub fn can_menu(&self, now: Instant) -> bool {
        self.loaded_at
            .is_some_and(|t| now - t >= Duration::from_millis(250))
    }
}

fn game_rect(mode: usize) -> RR {
    match mode {
        0 => RR::new(320.0, 60.0, 1280.0, 960.0, 0.0),
        1 => RR::new(240.0, 0.0, 1440.0, 1080.0, 0.0),
        _ => RR::new(0.0, 0.0, W, 1080.0, 0.0),
    }
}

fn menu_box(mode: usize) -> RR {
    let h = if mode == 2 { 522.0 } else { 696.0 };
    RR::new(96.0, 212.0, 928.0, h, 24.0)
}

fn menu_rect(mode: usize) -> RR {
    match mode {
        0 => RR::new(96.0 + 51.5, 212.0 + 38.5, 825.0, 619.0, 8.0),
        m => menu_box(m),
    }
}

fn tile(i: usize, rise: f32) -> RR {
    let (row, c0, c1) = SPANS[i];
    let n = (c1 - c0) as f32;
    let y = QY + ROW_H[..row].iter().sum::<f32>() + row as f32 * QGAP + rise;
    RR::new(
        QX + c0 as f32 * (COL_W + QGAP),
        y,
        n * COL_W + (n - 1.0) * QGAP,
        ROW_H[row],
        28.0,
    )
}

fn slot_rect(i: usize, rise: f32) -> RR {
    let (c, r) = (i % 4, i / 4);
    RR::new(
        SLOT_X + c as f32 * (SHOT.0 + SLOT_GAP),
        SLOT_Y + r as f32 * SLOT_PITCH_Y + rise,
        SHOT.0,
        SHOT.1,
        24.0,
    )
}

fn minutes_now() -> i64 {
    chrono::Local::now().timestamp() / 60
}

impl App {
    /// Starts game `g`: its picture grows from `src` to full screen and waits on the core.
    pub(super) fn play_launch(&mut self, g: usize, src: RR, back: Screen) {
        let p = &mut self.play;
        p.game = Some(g);
        p.back = back;
        p.started = self.now;
        p.frame.jump(src);
        p.frame.set(game_rect(p.mode));
        p.loaded = false;
        p.loaded_at = None;
        p.first = Fade::new(0.0, 120.0, 120.0);
        p.blur = Fade::new(1.0, 180.0, 180.0);
        p.menu = Fade::new(0.0, 180.0, 180.0);
        p.grid = Fade::new(0.0, 180.0, 120.0);
        p.slots = None;
        p.slots_vis = Fade::new(0.0, 180.0, 120.0);
        p.focus = RESUME;
        self.bd_want = Some(self.m.games[g].art);
        self.go(Screen::Game);
    }

    pub(super) fn game_press(&mut self, p: Press) {
        // B cancels while it loads.
        if !self.play.loaded && p.b == Button::B && !p.repeat {
            self.play.game = None;
            let back = self.play.back;
            self.go(back);
            if back == Screen::Home {
                self.home_enter(false);
            }
        }
    }

    pub(super) fn quick_open(&mut self) {
        let p = &mut self.play;
        p.focus = RESUME;
        p.grid = Fade::new(0.0, 180.0, 120.0);
        p.grid_at = Some(self.now + Duration::from_millis(60));
        p.blur.set(true);
        p.menu.set(true);
        p.slots = None;
        p.slots_vis = Fade::new(0.0, 180.0, 120.0);
        p.frame.set(menu_rect(p.mode));
        self.go(Screen::Quick);
    }

    pub(super) fn quick_close(&mut self) {
        let p = &mut self.play;
        p.grid.set(false);
        p.grid_at = None;
        p.blur.set(false);
        p.menu.set(false);
        p.slots = None;
        p.slots_vis.set(false);
        p.frame.set(game_rect(p.mode));
        self.go(Screen::Game);
    }

    fn quick_level(&self, i: usize) -> u8 {
        self.settings.level(if i == VOLUME {
            Id::Volume
        } else {
            Id::Brightness
        })
    }

    pub(super) fn quick_press(&mut self, p: Press) {
        if self.play.slots.is_some() {
            self.slots_press(p);
            return;
        }
        let f = self.play.focus;
        let (row, _, _) = SPANS[f];
        match p.b {
            Button::Left | Button::Right => {
                let dir: i32 = if p.b == Button::Left { -1 } else { 1 };
                if f == VOLUME || f == BRIGHTNESS {
                    let v = self.quick_level(f) as i32 + 5 * dir;
                    if !(0..=100).contains(&v) {
                        if !p.repeat {
                            self.bump(p.b);
                        }
                        return;
                    }
                    let id = if f == VOLUME { Id::Volume } else { Id::Brightness };
                    self.settings.set_level(id, v as u8);
                    return;
                }
                let next = (0..8).find(|&j| {
                    SPANS[j].0 == row && {
                        let here = SPANS[f].1 as i32;
                        let there = SPANS[j].1 as i32;
                        if dir < 0 {
                            SPANS[j].2 as i32 == here
                        } else {
                            there == SPANS[f].2 as i32
                        }
                    }
                });
                match next {
                    Some(j) => {
                        self.play.focus = j;
                        self.play.col = SPANS[j].1;
                    }
                    None => {
                        if !p.repeat {
                            self.bump(p.b);
                        }
                    }
                }
            }
            Button::Up | Button::Down => {
                let next_row = if p.b == Button::Up {
                    row.checked_sub(1)
                } else {
                    Some(row + 1).filter(|&r| r < ROW_H.len())
                };
                let Some(nr) = next_row else {
                    if !p.repeat {
                        self.bump(p.b);
                    }
                    return;
                };
                // Back to the column focus came from.
                let col = self.play.col;
                let j = (0..8)
                    .filter(|&j| SPANS[j].0 == nr)
                    .find(|&j| SPANS[j].1 <= col && col < SPANS[j].2)
                    .unwrap_or_else(|| (0..8).find(|&j| SPANS[j].0 == nr).unwrap_or(0));
                self.play.focus = j;
            }
            Button::A if !p.repeat => match f {
                RESUME => self.quick_close(),
                SAVE => self.slots_open(false),
                LOAD => {
                    let g = self.play.game.unwrap_or(0);
                    if self.m.saves_newest(g).is_empty() {
                        self.bump(Button::Right);
                    } else {
                        self.slots_open(true);
                    }
                }
                SCREEN => {
                    let p = &mut self.play;
                    p.mode = (p.mode + 1) % MODES.len();
                    p.frame.set(menu_rect(p.mode));
                }
                SETTINGS => self.settings_open(From::Quick),
                QUIT => self.quit_game(),
                _ => {}
            },
            Button::B if !p.repeat => self.quick_close(),
            _ => {}
        }
    }

    fn slots_open(&mut self, load: bool) {
        let g = self.play.game.unwrap_or(0);
        let saves = &self.m.games[g].saves;
        let (list, focus) = if load {
            let mut v = vec![Slot::Resume];
            v.extend(self.m.saves_newest(g).into_iter().map(Slot::Used));
            (v, 0)
        } else {
            let v: Vec<Slot> = (0..SLOTS)
                .map(|i| {
                    if saves[i].is_some() {
                        Slot::Used(i)
                    } else {
                        Slot::Empty(i)
                    }
                })
                .collect();
            // The first empty slot, else the oldest.
            let f = (0..SLOTS)
                .find(|&i| saves[i].is_none())
                .or_else(|| (0..SLOTS).min_by_key(|&i| saves[i].map_or(0, |s| s.at)))
                .unwrap_or(0);
            (v, f)
        };
        self.play.slots = Some(Slots {
            load,
            list,
            focus,
            confirm: None,
            saved: None,
            pop: Spring::unit(1.0, BOUNCE),
        });
        self.play.slots_vis = Fade::new(0.0, 180.0, 120.0);
        self.play.slots_vis.set(true);
        self.play.grid.set(false);
        self.ring_snap = true;
    }

    fn slots_close(&mut self) {
        let p = &mut self.play;
        p.slots = None;
        p.slots_vis.set(false);
        p.grid.set(true);
        self.ring_snap = true;
    }

    fn slots_press(&mut self, p: Press) {
        let now = self.now;
        let g = self.play.game.unwrap_or(0);
        let Some(s) = &mut self.play.slots else {
            return;
        };
        if s.saved.is_some() {
            return;
        }
        let n = s.list.len();
        let f = s.focus;
        let next = match p.b {
            Button::Left if f % 4 > 0 => Some(f - 1),
            Button::Right if f % 4 < 3 && f + 1 < n => Some(f + 1),
            Button::Up if f >= 4 => Some(f - 4),
            Button::Down if f + 4 < n => Some(f + 4),
            Button::Left | Button::Right | Button::Up | Button::Down => None,
            _ => Some(usize::MAX),
        };
        match next {
            Some(usize::MAX) => {}
            Some(i) => {
                s.focus = i;
                s.confirm = None;
                return;
            }
            None => {
                s.confirm = None;
                if !p.repeat {
                    self.bump(p.b);
                }
                return;
            }
        }
        match p.b {
            Button::A if !p.repeat => {
                let slot = s.list[f];
                if s.load {
                    let label = match slot {
                        Slot::Resume => "Loaded the Resume point".to_string(),
                        Slot::Used(i) | Slot::Empty(i) => format!("Loaded slot {}", i + 1),
                    };
                    self.quick_close();
                    self.toast(&label);
                    return;
                }
                let i = match slot {
                    Slot::Empty(i) => Some(i),
                    Slot::Used(i) if s.confirm.is_some() => Some(i),
                    Slot::Used(_) => {
                        s.confirm = Some(now);
                        None
                    }
                    Slot::Resume => None,
                };
                if let Some(i) = i {
                    s.confirm = None;
                    s.saved = Some((i, now));
                    s.list[f] = Slot::Used(i);
                    s.pop.jump(0.9);
                    s.pop.set(1.0);
                    let shot = self.m.games[g].art;
                    self.m.games[g].saves[i] = Some(Save {
                        at: minutes_now(),
                        shot,
                    });
                }
            }
            Button::B if !p.repeat => self.slots_close(),
            _ => {}
        }
    }

    /// Quit asks nothing: it saves the Resume point and the frame flies into Home's
    /// first Continue card.
    fn quit_game(&mut self) {
        let Some(g) = self.play.game.take() else {
            return;
        };
        let game = &mut self.m.games[g];
        game.resume = true;
        game.minutes += 15;
        let art = game.art;
        self.m.recent.retain(|&x| x != g);
        self.m.recent.insert(0, g);
        let from = self.play.frame.get();
        let to = self.home_first_card();
        let mut fly = RectSpring::new(GLIDE);
        fly.jump(from);
        fly.set(to);
        self.play.fly = Some((art, fly));
        self.play.slots = None;
        self.play.grid.set(false);
        self.play.menu.set(false);
        self.bd_want = Some(art);
        self.go(Screen::Home);
        self.home_enter(false);
    }

    pub(super) fn play_update(&mut self) {
        let now = self.now;
        let p = &mut self.play;
        if p.game.is_none() {
            return;
        }
        // The stand-in "core" draws its first frame after a second.
        if !p.loaded && now - p.started >= Duration::from_millis(1000) {
            p.loaded = true;
            p.loaded_at = Some(now);
            p.first.set(true);
            p.blur.set(false);
            self.toast("Stand-in game · Home opens the menu");
        }
        let p = &mut self.play;
        if p.grid_at.is_some_and(|t| now >= t) {
            p.grid_at = None;
            p.grid.set(true);
        }
        if let Some(s) = &mut p.slots {
            if s.confirm.is_some_and(|t| now - t > Duration::from_secs(2)) {
                s.confirm = None;
            }
        }
        // After a save: back to the menu on Resume, with a toast.
        let saved = p
            .slots
            .as_ref()
            .and_then(|s| s.saved)
            .filter(|(_, t)| now - *t > Duration::from_millis(650));
        if let Some((i, _)) = saved {
            self.slots_close();
            self.play.focus = RESUME;
            self.toast(&format!("Saved to slot {}", i + 1));
        }

        if self.screen == Screen::Game {
            self.lifts.focus(None);
            self.ring_target = None;
            return;
        }
        let (id, target) = match &self.play.slots {
            Some(s) => (31_000 + s.focus as u32, slot_rect(s.focus, 0.0).scaled(1.05)),
            None => {
                let f = self.play.focus;
                (30_000 + f as u32, tile(f, 0.0).scaled(1.03))
            }
        };
        self.lifts.focus(Some(id));
        self.ring_target = Some(target);
    }

    pub(super) fn play_step(&mut self, dt: f32) -> bool {
        let p = &mut self.play;
        let mut busy = p.frame.step(dt);
        busy |= p.first.step(dt);
        busy |= p.blur.step(dt);
        busy |= p.menu.step(dt);
        busy |= p.grid.step(dt);
        busy |= p.slots_vis.step(dt);
        if let Some(s) = &mut p.slots {
            busy |= s.pop.step(dt);
            busy |= s.confirm.is_some() || s.saved.is_some();
        }
        if let Some((_, f)) = &mut p.fly {
            if !f.step(dt) {
                p.fly = None;
            }
            busy = true;
        }
        busy |= p.game.is_some() && !p.loaded;
        busy |= p.grid_at.is_some();
        busy
    }

    pub(super) fn play_draw_fly(&mut self) {
        let now = self.now;
        let Some((art, f)) = &self.play.fly else {
            return;
        };
        let (art, r) = (*art, f.get());
        if let Some((tex, _)) = self.a.art(art, 1440, 1080, now) {
            self.g.tex_rr(tex, r, [0.0, 0.0, 1.0, 1.0], white(1.0));
        }
    }

    pub(super) fn play_draw(&mut self) {
        let Some(g) = self.play.game else {
            return;
        };
        let now = self.now;
        let base = self.g.alpha;
        let art = self.m.games[g].art;
        let p = &self.play;
        let menu = p.menu.eased();
        let sv = p.slots_vis.eased();
        let fr = p.frame.get();
        let first = p.first.eased();
        let mode = p.mode;

        // The frame: dimmed to 50% while loading, sharp once the first frame arrives.
        self.g.alpha = base * (1.0 - sv);
        if menu > 0.0 {
            if mode == 0 {
                self.g.fill_rr(menu_box(0), black(menu));
            }
            self.g.shadow(fr, 32.0, 80.0, 0.45 * menu);
        }
        let k = 0.5 + 0.5 * first;
        if let Some((tex, f)) = self.a.art(art, 1440, 1080, now) {
            self.g.tex_rr(tex, fr, [0.0, 0.0, 1.0, 1.0], [k, k, k, f]);
        }
        if menu > 0.0 {
            self.g.stroke_rr(fr, -1.5, 0.0, &|_, _| white(0.12 * menu));
        }
        // The spinner, if the core hasn't drawn 400 ms after A.
        let t = (now - self.play.started).as_secs_f32() * 1000.0;
        let sa = ((t - 400.0) / 150.0).clamp(0.0, 1.0) * (1.0 - first);
        if sa > 0.0 {
            self.g.alpha = base * sa;
            self.glass(RR::new(912.0, 884.0, 96.0, 96.0, 48.0), false);
            let s = self.secs();
            self.spinner(960.0, 932.0, 24.0, 6.0, s);
        }
        self.g.alpha = base;

        let grid = self.play.grid.eased();
        if grid > 0.0 {
            self.g.alpha = base * grid;
            self.quick_grid_draw(24.0 * (1.0 - grid));
            self.g.alpha = base;
        }
        if sv > 0.0 {
            self.g.alpha = base * sv;
            self.slots_draw(24.0 * (1.0 - sv));
            self.g.alpha = base;
        }
        if self.screen == Screen::Quick {
            let on_slider = matches!(self.play.focus, VOLUME | BRIGHTNESS);
            let hints: Vec<(&str, &str)> = match &self.play.slots {
                Some(s) => {
                    let a = match s.list.get(s.focus) {
                        _ if s.load => "Load",
                        Some(Slot::Used(_)) => "Overwrite",
                        _ => "Save",
                    };
                    vec![("B", "Back"), ("A", a)]
                }
                None if on_slider => vec![(LR, "Adjust"), ("B", "Resume")],
                None => vec![("B", "Resume"), ("A", "Select")],
            };
            self.hints(&hints);
        }
    }

    fn quick_grid_draw(&mut self, rise: f32) {
        let now = self.now;
        let g = self.play.game.unwrap_or(0);
        let focus = self.play.focus;
        let open = self.play.slots.is_none() && self.screen == Screen::Quick;
        for i in 0..8 {
            let on = open && i == focus;
            let lift = 1.0 + 0.03 * self.lifts.get(30_000 + i as u32);
            let mut r = tile(i, rise).scaled(lift);
            if on {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            let cy = r.cy();
            match i {
                RESUME => {
                    self.g.fill_rr(r, white(1.0));
                    let lw = self.t.measure("Resume", RESUME_ST);
                    let x0 = r.cx() - (36.0 + 18.0 + lw) / 2.0;
                    self.icon(Icon::Play, x0, cy - 18.0, 36.0, black(1.0));
                    self.t.draw(
                        &mut self.g,
                        "Resume",
                        RESUME_ST,
                        x0 + 36.0 + 18.0,
                        cy - 22.0,
                        black(1.0),
                    );
                }
                SAVE | LOAD => {
                    let base = self.g.alpha;
                    let latest = self.m.saves_newest(g).first().copied();
                    let disabled = i == LOAD && latest.is_none();
                    if disabled {
                        self.g.alpha = base * 0.4;
                    }
                    if let Some(slot) = latest.filter(|_| i == LOAD) {
                        // The latest save shows behind its label.
                        let shot = self.m.games[g].saves[slot].unwrap().shot;
                        if self.saver {
                            self.g.fill_rr(r, hex(0x222226, 1.0));
                        } else if let Some((tex, f)) = self.a.art(shot, 364, 176, now) {
                            self.g.tex_rr(tex, r, [0.0, 0.0, 1.0, 1.0], white(f));
                        }
                        self.g.fill_rr_v(r, &|fy| black(0.2 + 0.58 * fy));
                        if on {
                            self.g.fill_rr(r, white(0.08));
                        }
                        self.g.stroke_rr(r, -1.5, 0.0, &|_, _| white(0.14));
                    } else {
                        self.card_surface(r, on, false);
                    }
                    let ic = if i == SAVE { Icon::Save } else { Icon::Load };
                    self.icon(ic, r.x + 30.0, r.y + 26.0, 44.0, white(1.0));
                    let label = if i == SAVE { "Save" } else { "Load" };
                    self.t.draw(
                        &mut self.g,
                        label,
                        BIG,
                        r.x + 30.0,
                        r.y + r.h - 26.0 - 40.0,
                        white(1.0),
                    );
                    self.g.alpha = base;
                }
                VOLUME | BRIGHTNESS => {
                    self.card_surface(r, on, false);
                    let v = self.quick_level(i) as f32 / 100.0;
                    self.g.bar_fill(r, v, white(1.0));
                    let ic = if i == VOLUME { Icon::Volume } else { Icon::Sun };
                    self.icon(ic, r.x + 30.0, cy - 20.0, 40.0, black(1.0));
                }
                SCREEN => {
                    self.card_surface(r, on, false);
                    self.icon(Icon::Screen, r.x + 28.0, cy - 20.0, 40.0, white(1.0));
                    let mode = self.play.mode;
                    self.t.draw(
                        &mut self.g,
                        MODES[mode],
                        SMALL,
                        r.x + 28.0 + 40.0 + 16.0,
                        cy - 18.0,
                        white(1.0),
                    );
                    for d in 0..3 {
                        let x = r.x + r.w - 28.0 - 46.0 + d as f32 * 18.0;
                        let a = if d == mode { 1.0 } else { 0.3 };
                        self.g
                            .fill_rr(RR::new(x, cy - 5.0, 10.0, 10.0, 5.0), white(a));
                    }
                }
                _ => {
                    self.card_surface(r, on, false);
                    let (ic, label, c) = if i == SETTINGS {
                        (Icon::Settings, "Settings", white(1.0))
                    } else {
                        (Icon::Quit, "Quit", hex(CORAL, 1.0))
                    };
                    self.icon(ic, r.cx() - 18.0, cy - 40.0, 36.0, c);
                    self.t
                        .draw_center(&mut self.g, label, SMALL, r.cx(), cy + 4.0, white(1.0));
                }
            }
        }
        if open {
            self.draw_ring();
        }
    }

    fn slots_draw(&mut self, rise: f32) {
        let now = self.now;
        let g = self.play.game.unwrap_or(0);
        let Some(s) = &self.play.slots else {
            return;
        };
        let load = s.load;
        let list = s.list.clone();
        let focus = s.focus;
        let confirm = s.confirm;
        let saved = s.saved;
        let pop = s.pop.x;
        let title = if load { "Load" } else { "Save" };
        self.t
            .draw(&mut self.g, title, text::TITLE_M, 96.0, 44.0, white(1.0));
        for (k, slot) in list.iter().enumerate() {
            let on = k == focus;
            let lift = 1.0 + 0.05 * self.lifts.get(31_000 + k as u32);
            let mut r = slot_rect(k, rise).scaled(lift);
            let just = saved.is_some_and(|(i, _)| *slot == Slot::Used(i));
            if just {
                r = r.scaled(pop);
            }
            if on {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            let (shot, caption) = match *slot {
                Slot::Resume => (Some(self.m.games[g].art), "Resume point".to_string()),
                Slot::Used(i) => {
                    let sv = self.m.games[g].saves[i].unwrap();
                    (Some(sv.shot), model::when(sv.at))
                }
                Slot::Empty(_) => (None, String::new()),
            };
            match shot {
                Some(shot) => {
                    if !self.saver {
                        self.g.shadow(r, 20.0, 48.0, 0.3);
                    }
                    match self.a.art(shot, SHOT.0 as u32, SHOT.1 as u32, now) {
                        Some((tex, f)) => {
                            self.g.tex_rr(tex, r, [0.0, 0.0, 1.0, 1.0], white(f));
                        }
                        None => self.g.fill_rr(r, white(0.08)),
                    }
                    self.g.stroke_rr(r, -1.5, 0.0, &|_, _| white(0.12));
                }
                None => {
                    self.card_surface(r, on, false);
                    let c = white(0.55);
                    self.g
                        .fill_rr(RR::new(r.cx() - 12.0, r.cy() - 1.25, 24.0, 2.5, 1.25), c);
                    self.g
                        .fill_rr(RR::new(r.cx() - 1.25, r.cy() - 12.0, 2.5, 24.0, 1.25), c);
                }
            }
            // "Press A again" over a used slot, with an amber bar draining for 2 s.
            if on && !load {
                if let (Some(t), Slot::Used(_)) = (confirm, slot) {
                    self.g.fill_rr(r, black(0.5));
                    self.t.draw_center(
                        &mut self.g,
                        "Press A again",
                        HEAVY,
                        r.cx(),
                        r.cy() - 20.0,
                        white(1.0),
                    );
                    let left = 1.0 - (now - t).as_secs_f32() / 2.0;
                    let track = RR::new(r.x + 24.0, r.y + r.h - 32.0, r.w - 48.0, 8.0, 4.0);
                    self.g.fill_rr(track, white(0.25));
                    self.g.fill_rr(
                        RR::new(track.x, track.y, (track.w * left).max(8.0), 8.0, 4.0),
                        hex(AMBER, 1.0),
                    );
                }
            }
            if let Some((_, t)) = saved.filter(|_| just) {
                let fl = 1.0 - (now - t).as_secs_f32() / 0.08;
                if fl > 0.0 {
                    self.g.fill_rr(r, white(fl));
                }
            }
            if !caption.is_empty() {
                let c = if on { white(1.0) } else { white(0.72) };
                self.t
                    .draw(&mut self.g, &caption, text::META, r.x, r.y + r.h + 14.0, c);
            }
        }
        self.draw_ring();
    }
}
