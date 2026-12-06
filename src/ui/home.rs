//! Home: hero art and title, the Continue row, and the console row.

use super::{row_scroll, span_scroll, App, From, Screen, DEFAULT_BACKDROP, EDGE};
use crate::anim::{Fade, Spring, GLIDE, SNAP};
use crate::art::Icon;
use crate::gfx::{black, hex, white, RR, W};
use crate::input::{Button, Press};
use crate::model::{Model, Shelf};
use crate::text::{self, Style};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const TOP_Y: f32 = 40.0;
const CONT_Y: f32 = 470.0;
const CARD: (f32, f32) = (392.0, 294.0);
const CARD_GAP: f32 = 32.0;
const CONS_Y: f32 = 812.0;
const TILE: (f32, f32) = (216.0, 160.0);
const TILE_GAP: f32 = 24.0;
const LIFT: f32 = 0.05;
/// Hero art: 1195×896 anchored top right.
const HERO: (f32, f32, f32, f32) = (725.0, 0.0, 1195.0, 896.0);
/// Gameplay clips are decoded at this size (the hero's shape) and scaled up.
const CLIP: (u32, u32) = (640, 480);
/// How long a game stays in the hero before its clip starts.
const CLIP_WAIT: Duration = Duration::from_millis(700);
/// How long the focus rests on a Continue card before its save screenshot fades in.
const SHOT_WAIT: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hero {
    Game(usize),
    Shelf(usize),
}

pub struct HomeState {
    /// 0 top bar, 1 Continue, 2 consoles.
    band: usize,
    idx: [usize; 3],
    seen: [bool; 3],
    cont_scroll: Spring,
    cons_scroll: Spring,
    dim_cont: Spring,
    dim_cons: Spring,
    hero_shown: Option<Hero>,
    hero_want: Option<Hero>,
    hero_a: f32,
    /// The hero game's clip, playing, and how far it has faded in over the art.
    clip: Option<(usize, crate::video::Player)>,
    clip_a: f32,
    /// The hero game, whether it has a clip, and since when it has been the hero.
    clip_for: Option<(usize, Option<PathBuf>, Instant)>,
    /// The Continue card in focus and since when.
    rest: Option<(usize, Instant)>,
    /// The Continue card showing its newest save's screenshot over the box art, and how far
    /// it has faded in.
    shot_card: Option<usize>,
    shot_a: f32,
}

impl HomeState {
    pub fn new() -> HomeState {
        HomeState {
            band: 1,
            idx: [0; 3],
            seen: [false, true, false],
            cont_scroll: Spring::px(0.0, GLIDE),
            cons_scroll: Spring::px(0.0, GLIDE),
            dim_cont: Spring::unit(0.0, SNAP),
            dim_cons: Spring::unit(1.0, SNAP),
            hero_shown: None,
            hero_want: None,
            hero_a: 0.0,
            clip: None,
            clip_a: 0.0,
            clip_for: None,
            rest: None,
            shot_card: None,
            shot_a: 0.0,
        }
    }
}

const EMPTY: RR = RR {
    x: 580.0,
    y: 258.0,
    w: 760.0,
    h: 564.0,
    r: 40.0,
};
const BTN: Style = Style {
    size: 30.0,
    line: 40.0,
    weight: 800,
    track: 0.0,
};

fn top_rect(i: usize) -> RR {
    RR::new(EDGE + i as f32 * 80.0, TOP_Y, 64.0, 64.0, 32.0)
}


fn tile_rect(i: usize, scroll: f32) -> RR {
    RR::new(
        EDGE + i as f32 * (TILE.0 + TILE_GAP) - scroll,
        CONS_Y,
        TILE.0,
        TILE.1,
        28.0,
    )
}

impl App {
    fn band_len(&self, band: usize) -> usize {
        match band {
            0 => 2,
            1 => self.m.recent.len(),
            _ => self.m.shelves().len(),
        }
    }

    /// A Continue card's width: the height times the box art's shape, so the cover fills
    /// it uncropped. Painted art keeps the standard card. The save screenshot that fades in
    /// over it is cropped to the same shape.
    fn card_w(&self, i: usize) -> f32 {
        let game = &self.m.games[self.m.recent[i]];
        match game.aspect {
            Some(a) if game.art.cover != 0 => (CARD.1 * a).clamp(200.0, 540.0).round(),
            _ => CARD.0,
        }
    }

    /// Where Continue card `i` starts, before scrolling.
    fn card_x(&self, i: usize) -> f32 {
        EDGE + (0..i).map(|j| self.card_w(j) + CARD_GAP).sum::<f32>()
    }

    fn card_rect(&self, i: usize, scroll: f32) -> RR {
        RR::new(self.card_x(i) - scroll, CONT_Y, self.card_w(i), CARD.1, 24.0)
    }

    fn home_rect(&self, band: usize, i: usize, target: bool) -> RR {
        let h = &self.home;
        let pick = |s: &Spring| if target { s.target } else { s.x };
        match band {
            0 => top_rect(i),
            1 => self.card_rect(i, pick(&h.cont_scroll)),
            _ => tile_rect(i, pick(&h.cons_scroll)),
        }
    }

    /// A tap: focuses what is under it. Some(true) if that already had the focus.
    pub(super) fn home_tap(&mut self, x: f32, y: f32) -> Option<bool> {
        if self.m.games.is_empty() {
            return self.rescan_rect().contains(x, y).then_some(true);
        }
        for band in 0..3 {
            for i in 0..self.band_len(band) {
                if !self.home_rect(band, i, false).contains(x, y) {
                    continue;
                }
                let was = self.home.band == band && self.home.idx[band] == i;
                if !was {
                    self.home.band = band;
                    self.home.idx[band] = i;
                    self.home.seen[band] = true;
                    self.moved();
                    self.home_scroll();
                }
                return Some(was);
            }
        }
        None
    }

    /// Called when Home becomes the screen. `first` is the very first frame after boot.
    pub(super) fn home_enter(&mut self, first: bool) {
        if first {
            self.home.band = 1;
            self.home.idx[1] = 0;
        }
        self.ring_snap = true;
    }

    /// Back from a library: focus lands on that console's tile.
    pub(super) fn home_enter_shelf(&mut self, shelf: usize) {
        self.home.band = 2;
        self.home.idx[2] = shelf;
        self.home.seen[2] = true;
        let n = self.band_len(2);
        let t = row_scroll(self.home.cons_scroll.target, shelf, n, TILE.0, TILE_GAP);
        self.home.cons_scroll.set(t);
        self.ring_snap = true;
    }

    pub(super) fn home_press(&mut self, p: Press) {
        if self.m.games.is_empty() {
            self.empty_press(p);
            return;
        }
        let h = &self.home;
        let (band, i) = (h.band, h.idx[h.band]);
        match p.b {
            Button::Left | Button::Right => {
                let n = self.band_len(band);
                let next = if p.b == Button::Left {
                    i.checked_sub(1)
                } else {
                    Some(i + 1).filter(|&j| j < n)
                };
                match next {
                    Some(j) => {
                        self.home.idx[band] = j;
                        self.moved();
                        self.home_scroll();
                    }
                    None => {
                        if !p.repeat {
                            self.bump(p.b)
                        }
                    }
                }
            }
            Button::Up | Button::Down => {
                let next = if p.b == Button::Up {
                    band.checked_sub(1)
                } else {
                    Some(band + 1).filter(|&b| b < 3)
                };
                let Some(nb) = next else {
                    if !p.repeat {
                        self.bump(p.b);
                    }
                    return;
                };
                if !self.home.seen[nb] {
                    // First visit: the item closest in x to where the ring is.
                    let cx = self.ring.get().cx();
                    let n = self.band_len(nb);
                    let best = (0..n)
                        .min_by(|&a, &b| {
                            let da = (self.home_rect(nb, a, true).cx() - cx).abs();
                            let db = (self.home_rect(nb, b, true).cx() - cx).abs();
                            da.total_cmp(&db)
                        })
                        .unwrap_or(0);
                    self.home.idx[nb] = best;
                    self.home.seen[nb] = true;
                }
                self.home.band = nb;
                self.moved();
                self.home_scroll();
            }
            Button::A if !p.repeat => match band {
                0 if i == 0 => self.settings_open(From::Home),
                0 => self.power_sheet(),
                1 => {
                    let g = self.m.recent[i];
                    let r = self.home_rect(1, i, false).scaled(1.0 + LIFT);
                    let state = self.m.games[g].resume.then_some("resume");
                    self.play_launch(g, r, Screen::Home, state);
                }
                _ => {
                    let shelf = self.m.shelves()[i];
                    self.lib_open(shelf);
                }
            },
            Button::X if !p.repeat && band == 1 => {
                let g = self.m.recent[i];
                self.detail_open(g, From::Home);
            }
            _ => {}
        }
    }

    fn home_scroll(&mut self) {
        let h = &self.home;
        let n = self.m.recent.len();
        let c = if n == 0 {
            0.0
        } else {
            let f = h.idx[1];
            let (a, b) = (f.saturating_sub(1), (f + 1).min(n - 1));
            span_scroll(
                h.cont_scroll.target,
                self.card_x(a),
                self.card_x(b) + self.card_w(b),
            )
        };
        let s = row_scroll(
            h.cons_scroll.target,
            h.idx[2],
            self.m.shelves().len(),
            TILE.0,
            TILE_GAP,
        );
        self.home.cont_scroll.set(c);
        self.home.cons_scroll.set(s);
    }

    pub(super) fn home_update(&mut self) {
        if self.m.games.is_empty() {
            self.empty_update();
            return;
        }
        let (band, i) = (self.home.band, self.home.idx[self.home.band]);
        let id = (band as u32 + 1) * 100 + i as u32;
        self.lifts.focus(Some(id));
        self.ring_target = Some(self.home_rect(band, i, true).scaled(1.0 + LIFT));
        match band {
            1 => {
                let g = self.m.recent[i];
                self.home.hero_want = Some(Hero::Game(g));
                self.bd_want = Some(self.m.games[g].art);
            }
            2 => self.home.hero_want = Some(Hero::Shelf(i)),
            _ => {}
        }
        if self.home.hero_want.is_none() {
            self.home.hero_want = Some(Hero::Game(self.m.recent[0]));
        }
        self.home.dim_cont.set(if band == 2 { 1.0 } else { 0.0 });
        self.home.dim_cons.set(if band == 2 { 0.0 } else { 1.0 });
    }

    pub(super) fn home_step(&mut self, dt: f32) -> bool {
        let rested = self.rested();
        let scanning = self.scan.is_some();
        let mut busy = self.home_shot_step(dt);
        let h = &mut self.home;
        busy |= h.cont_scroll.step(dt);
        busy |= h.cons_scroll.step(dt);
        busy |= h.dim_cont.step(dt);
        busy |= h.dim_cons.step(dt);
        if h.hero_shown.is_none() {
            h.hero_shown = h.hero_want;
        }
        if h.hero_shown != h.hero_want {
            if rested {
                h.hero_a -= dt * 1000.0 / 120.0;
                if h.hero_a <= 0.0 {
                    h.hero_a = 0.0;
                    h.hero_shown = h.hero_want;
                }
            }
            busy = true;
        } else if h.hero_a < 1.0 {
            h.hero_a = (h.hero_a + dt * 1000.0 / 180.0).min(1.0);
            busy = true;
        }
        busy || scanning
    }

    /// The focused Continue card's save screenshot: it fades in over the box art once the
    /// focus has rested there `SHOT_WAIT` on Home, and out again when the focus or Home
    /// goes, so coming back starts from the box art. Returns true while waiting or fading.
    fn home_shot_step(&mut self, dt: f32) -> bool {
        let now = self.now;
        let shown = self.screen == Screen::Home && !self.ov_open && self.splash.is_none();
        let want = (shown && self.home.band == 1)
            .then(|| self.home.idx[1])
            .filter(|&i| {
                self.m
                    .recent
                    .get(i)
                    .is_some_and(|&g| self.m.games[g].shot.is_some())
            });
        let h = &mut self.home;
        if h.rest.map(|r| r.0) != want {
            h.rest = want.map(|i| (i, now));
        }
        if h.shot_card != want && h.shot_card.is_some() {
            h.shot_a -= dt * 1000.0 / 180.0;
            if h.shot_a > 0.0 {
                return true;
            }
            h.shot_a = 0.0;
            h.shot_card = None;
        }
        let Some((i, since)) = h.rest else {
            return false;
        };
        if now - since < SHOT_WAIT {
            return true;
        }
        h.shot_card = Some(i);
        if h.shot_a < 1.0 {
            h.shot_a = (h.shot_a + dt * 1000.0 / 400.0).min(1.0);
            return true;
        }
        false
    }

    /// Plays the hero game's clip once it has been the hero a moment, while Home is on
    /// screen and awake. Returns true while frames are coming.
    pub(super) fn home_clip(&mut self, dt: f32) -> bool {
        let hero = match self.home.hero_shown {
            Some(Hero::Game(g)) => Some(g),
            _ => None,
        };
        let awake = self.screen == Screen::Home
            && !self.ov_open
            && !self.dimmed
            && !self.sleeping
            && !self.saver
            && self.splash.is_none();
        let keep = awake && hero.is_some() && self.home.clip.as_ref().map(|c| c.0) == hero;
        if !keep && self.home.clip.is_some() {
            self.home.clip = None;
            self.home.clip_a = 0.0;
        }
        let Some(g) = hero.filter(|_| awake) else {
            self.home.clip_for = None;
            return false;
        };
        if self.home.clip_for.as_ref().map(|c| c.0) != Some(g) {
            self.home.clip_for = Some((g, self.m.clip(g), self.now));
        }
        let settled = self.home.hero_want == self.home.hero_shown && self.home.hero_a >= 1.0;
        if self.home.clip.is_none() && settled {
            if let Some((_, Some(path), since)) = &self.home.clip_for {
                if self.now - *since >= CLIP_WAIT {
                    match crate::video::Player::start(path, CLIP.0, CLIP.1) {
                        Some(p) => self.home.clip = Some((g, p)),
                        // No ffmpeg: don't try again for this game.
                        None => self.home.clip_for = Some((g, None, self.now)),
                    }
                }
            }
        }
        let Some((_, p)) = &mut self.home.clip else {
            return false;
        };
        let fresh = p.poll(&self.g);
        if p.frame().is_some() && self.home.clip_a < 1.0 {
            self.home.clip_a = (self.home.clip_a + dt * 1000.0 / 400.0).min(1.0);
            return true;
        }
        fresh
    }

    pub(super) fn home_draw(&mut self) {
        if self.m.games.is_empty() {
            self.empty_draw();
            return;
        }
        let now = self.now;
        let base = self.g.alpha;
        let ha = self.home.hero_a * self.home.hero_a * (3.0 - 2.0 * self.home.hero_a);

        // Hero: sharp art masked into the backdrop, or the focused console's render.
        match self.home.hero_shown {
            Some(Hero::Game(g)) => {
                let art = self.m.games[g].art;
                // The clip fades in over the art and the art goes, so it can't show through.
                let clip_in = match self.home.clip.as_ref().filter(|c| c.0 == g) {
                    Some((_, p)) if p.frame().is_some() => {
                        let ca = self.home.clip_a;
                        ca * ca * (3.0 - 2.0 * ca)
                    }
                    _ => 0.0,
                };
                if let Some((tex, f)) = self.a.art(art, HERO.2 as u32, HERO.3 as u32, now) {
                    let a = ha * f * (1.0 - clip_in);
                    self.g.grid(
                        HERO,
                        &[0.0, 0.38, 1.0],
                        &[0.0, 0.5, 0.92, 1.0],
                        4,
                        Some((tex, [0.0, 0.0, 1.0, 1.0])),
                        &|fx, fy| {
                            let mx = (fx / 0.38).min(1.0);
                            let my = if fy <= 0.5 {
                                1.0
                            } else {
                                (1.0 - (fy - 0.5) / 0.42).max(0.0)
                            };
                            [0.62, 0.62, 0.62, a * mx * my]
                        },
                    );
                }
                let clip = self.home.clip.as_ref().filter(|c| c.0 == g);
                if let Some(tex) = clip.and_then(|c| c.1.frame()) {
                    let a = ha * clip_in;
                    self.g.grid(
                        HERO,
                        &[0.0, 0.38, 1.0],
                        &[0.0, 0.5, 0.92, 1.0],
                        4,
                        Some((tex, [0.0, 0.0, 1.0, 1.0])),
                        &|fx, fy| {
                            let mx = (fx / 0.38).min(1.0);
                            let my = if fy <= 0.5 {
                                1.0
                            } else {
                                (1.0 - (fy - 0.5) / 0.42).max(0.0)
                            };
                            [0.72, 0.72, 0.72, a * mx * my]
                        },
                    );
                }
            }
            Some(Hero::Shelf(s)) => {
                self.g.alpha = base * ha;
                self.shelf_art(s, RR::new(1200.0, 56.0, 600.0, 420.0, 0.0), true);
                self.g.alpha = base;
            }
            None => {}
        }
        // Left scrim keeps the title readable.
        self.g.grid(
            (0.0, 0.0, W, 1080.0),
            &[0.0, 0.55, 1.0],
            &[0.0, 1.0],
            1,
            None,
            &|fx, _| black(0.35 * (1.0 - fx / 0.55).max(0.0)),
        );

        // Top bar: Settings and Power.
        for i in 0..2 {
            let on = self.home.band == 0 && self.home.idx[0] == i;
            let lift = 1.0 + LIFT * self.lifts.get(100 + i as u32);
            let mut r = top_rect(i).scaled(lift);
            if on {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            self.glass(r, on);
            let ic = if i == 0 { Icon::Settings } else { Icon::Power };
            let s = 32.0 * lift;
            self.icon(ic, r.cx() - s / 2.0, r.cy() - s / 2.0, s, white(1.0));
        }

        // Title follows the hero.
        let title = match self.home.hero_shown {
            Some(Hero::Game(g)) => self.m.games[g].title.clone(),
            Some(Hero::Shelf(s)) => self.m.shelf_name(self.m.shelves()[s]).to_string(),
            None => String::new(),
        };
        self.t
            .draw(&mut self.g, &title, text::TITLE_L, EDGE, 330.0, white(ha));

        // Continue.
        self.g.alpha = base * (1.0 - 0.45 * self.home.dim_cont.x);
        for (i, &g) in self.m.recent.clone().iter().enumerate() {
            let on = self.home.band == 1 && self.home.idx[1] == i;
            let lift = 1.0 + LIFT * self.lifts.get(200 + i as u32);
            let mut r = self.card_rect(i, self.home.cont_scroll.x).scaled(lift);
            if r.x > W || r.x + r.w < 0.0 {
                continue;
            }
            if on {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            self.g
                .shadow(r, 20.0, 40.0, if self.saver { 0.0 } else { 0.3 });
            let art = self.m.games[g].art;
            let (aw, ah) = (
                (self.card_w(i) * (1.0 + LIFT)).round() as u32,
                (CARD.1 * (1.0 + LIFT)).round() as u32,
            );
            match self.a.art(art, aw, ah, now) {
                Some((tex, f)) => {
                    if f < 1.0 {
                        self.g.fill_rr(r, white(0.08));
                    }
                    self.g.tex_rr(tex, r, [0.0, 0.0, 1.0, 1.0], white(f));
                }
                None => self.g.fill_rr(r, white(0.08)),
            }
            // The focused card loads its screenshot as soon as it has the focus, so it is
            // ready when the wait is over.
            let shot_a = if self.home.shot_card == Some(i) {
                self.home.shot_a
            } else {
                0.0
            };
            if on || shot_a > 0.0 {
                if let Some((png, _)) = self.m.games[g].shot.clone() {
                    if let Some((tex, f)) = self.a.shot(&png, aw, ah, now) {
                        if shot_a > 0.0 {
                            self.g.tex_rr(tex, r, [0.0, 0.0, 1.0, 1.0], white(shot_a * f));
                        }
                    }
                }
            }
            self.g.stroke_rr(r, -1.5, 0.0, &|_, _| white(0.12));
        }

        // Consoles: Favorites, All games, then each system.
        let shelves = self.m.shelves();
        let row_on = self.home.band == 2;
        for (i, &s) in shelves.iter().enumerate() {
            let on = row_on && self.home.idx[2] == i;
            let lift = 1.0 + LIFT * self.lifts.get(300 + i as u32);
            let mut r = tile_rect(i, self.home.cons_scroll.x).scaled(lift);
            if r.x > W || r.x + r.w < 0.0 {
                continue;
            }
            if on {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            self.g.alpha = base;
            if row_on {
                self.glass(r, on);
            } else {
                self.glass_quiet(r);
            }
            self.g.alpha = base * (1.0 - 0.45 * self.home.dim_cons.x);
            let inner = RR::new(
                r.cx() - 92.0 * lift,
                r.cy() - 69.0 * lift,
                184.0 * lift,
                138.0 * lift,
                0.0,
            );
            let _ = s;
            self.shelf_art(i, inner, false);
        }
        self.g.alpha = base;

        self.draw_ring();
        let resume = self
            .m
            .recent
            .get(self.home.idx[1])
            .is_some_and(|&g| self.m.games[g].resume);
        let hints: &[(&str, &str)] = match self.home.band {
            1 if resume => &[("X", "Details"), ("A", "Resume")],
            1 => &[("X", "Details"), ("A", "Play")],
            _ => &[("A", "Open")],
        };
        self.hints(hints);
    }

    /// A shelf's picture: the console render on a floor glow, or the Favorites / All games icon.
    pub(super) fn shelf_art(&mut self, shelf_idx: usize, r: RR, big: bool) {
        let now = self.now;
        let shelf = self.m.shelves()[shelf_idx];
        match shelf {
            Shelf::Favorites | Shelf::All => {
                let s = if big { 220.0 } else { 56.0 } * (r.h / if big { 420.0 } else { 138.0 });
                let (ic, c) = if shelf == Shelf::Favorites {
                    (Icon::Star, hex(0xFFB547, 1.0))
                } else {
                    (Icon::Grid, white(1.0))
                };
                self.icon(ic, r.cx() - s / 2.0, r.cy() - s / 2.0, s, c);
            }
            Shelf::Console(c) => {
                let con = &self.m.consoles[c];
                let (id, look) = (con.id, con.look);
                // The floor: a soft white glow where the console stands.
                let narrow = matches!(look.form, crate::art::Form::Tall);
                let fw = r.w * if narrow { 0.36 } else { 0.7 };
                let fy = r.y + r.h * 0.9;
                self.g.glow(
                    r.cx(),
                    fy,
                    fw / 2.0,
                    r.h * 0.06,
                    white(if big { 0.12 } else { 0.10 }),
                );
                let (pw, ph) = if big { (600, 420) } else { (194, 145) };
                if let Some((tex, f)) = self.a.console(c, id, look, pw, ph, now) {
                    self.g.tex_quad(tex, r.x, r.y, r.w, r.h, white(f));
                }
            }
        }
    }

    /// Focus on the first Continue card, scrolled home; returns where its ring goes.
    pub(super) fn home_first_card(&mut self) -> RR {
        self.home.band = 1;
        self.home.idx[1] = 0;
        self.home.seen[1] = true;
        self.home.cont_scroll.jump(0.0);
        self.home.hero_want = None;
        self.card_rect(0, 0.0).scaled(1.0 + LIFT)
    }

    fn rescan_rect(&mut self) -> RR {
        let label = self.rescan_label();
        let w = self.t.measure(&label, BTN) + 96.0 + if self.scan.is_some() { 52.0 } else { 0.0 };
        RR::new(EMPTY.cx() - w / 2.0, EMPTY.y + 424.0, w, 76.0, 38.0)
    }

    fn rescan_label(&self) -> String {
        match self.scan {
            Some(t) => {
                let n = ((self.now - t).as_secs_f32() * 140.0).min(214.0) as u32;
                format!("Scanning · {} files", n)
            }
            None => "Add games".to_string(),
        }
    }

    /// No games: Settings and Power, and one card whose button adds games over Wi-Fi.
    /// Y rescans the card. Up reaches the top bar.
    fn empty_press(&mut self, p: Press) {
        let h = &mut self.home;
        let band = h.band.min(1);
        match p.b {
            Button::Up if band == 1 => h.band = 0,
            Button::Down if band == 0 => h.band = 1,
            Button::Left if band == 0 && h.idx[0] > 0 => h.idx[0] -= 1,
            Button::Right if band == 0 && h.idx[0] < 1 => h.idx[0] += 1,
            Button::Up | Button::Down | Button::Left | Button::Right => {
                if !p.repeat {
                    self.bump(p.b);
                }
            }
            Button::A if !p.repeat => match (band, h.idx[0]) {
                (0, 0) => self.settings_open(From::Home),
                (0, _) => self.power_sheet(),
                _ if self.scan.is_none() => self.add_games_open(),
                _ => {}
            },
            Button::Y if !p.repeat && self.scan.is_none() => self.scan = Some(self.now),
            _ => {}
        }
    }

    /// Scans the card again, keeping the library's settings, and starts every screen that
    /// points into it afresh. Returns how many games there are.
    pub(super) fn library_reload(&mut self) -> usize {
        let (Some(games), Some(saves)) = (self.m.games_dir.clone(), self.m.saves_dir.clone())
        else {
            return self.m.games.len();
        };
        self.m.save_data();
        let mut m = Model::scan(&games, &saves, self.m.data.as_deref());
        m.set_region(self.settings.choice(super::cards::Id::ConsoleNames));
        m.sort = self.m.sort;
        m.fav_only = self.m.fav_only;
        self.m = m;
        self.home = HomeState::new();
        self.lib = super::LibState::new();
        self.detail = super::DetailState::new();
        self.home_enter(true);
        self.covers_new_games();
        self.clips_new_games();
        self.m.games.len()
    }

    fn empty_update(&mut self) {
        self.bd_want = Some(DEFAULT_BACKDROP);
        // The scan takes a moment, then the library is there.
        if let Some(t) = self.scan {
            if self.now - t > Duration::from_millis(1800) {
                self.scan = None;
                if self.m.games_dir.is_some() {
                    self.library_reload();
                } else {
                    self.m = Model::fake();
                }
                let n = self.m.games.len();
                if n == 0 {
                    self.toast("Still no games");
                    return;
                }
                let first = self
                    .m
                    .shelves()
                    .iter()
                    .position(|s| matches!(s, Shelf::Console(_)))
                    .unwrap_or(0);
                self.home = HomeState::new();
                self.home_enter_shelf(first);
                self.vis_home = Fade::new(0.0, 180.0, 120.0);
                self.vis_home.set(true);
                self.toast(&format!("{} games", n));
                return;
            }
        }
        let band = self.home.band.min(1);
        self.home.band = band;
        let r = if band == 0 {
            top_rect(self.home.idx[0]).scaled(1.0 + LIFT)
        } else {
            self.rescan_rect().scaled(1.04)
        };
        let id = if band == 0 {
            100 + self.home.idx[0] as u32
        } else {
            700
        };
        self.lifts.focus(Some(id));
        self.ring_target = Some(r);
    }

    fn empty_draw(&mut self) {
        for i in 0..2 {
            let on = self.home.band == 0 && self.home.idx[0] == i;
            let lift = 1.0 + LIFT * self.lifts.get(100 + i as u32);
            let mut r = top_rect(i).scaled(lift);
            if on {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            self.glass(r, on);
            let ic = if i == 0 { Icon::Settings } else { Icon::Power };
            let s = 32.0 * lift;
            self.icon(ic, r.cx() - s / 2.0, r.cy() - s / 2.0, s, white(1.0));
        }
        self.glass(EMPTY, false);
        self.icon(
            Icon::Cartridge,
            EMPTY.cx() - 56.0,
            EMPTY.y + 64.0,
            112.0,
            white(0.6),
        );
        self.t.draw_center(
            &mut self.g,
            "No games yet",
            text::TITLE_M,
            EMPTY.cx(),
            EMPTY.y + 212.0,
            white(1.0),
        );
        let lines = self.t.wrap(
            "Send them from a phone or computer, or copy them to the microSD card.",
            text::BODY,
            EMPTY.w - 128.0,
            2,
        );
        for (k, l) in lines.iter().enumerate() {
            self.t.draw_center(
                &mut self.g,
                l,
                text::BODY,
                EMPTY.cx(),
                EMPTY.y + 284.0 + k as f32 * 46.0,
                white(0.72),
            );
        }
        let on = self.home.band == 1;
        let lift = 1.0 + 0.04 * self.lifts.get(700);
        let mut b = self.rescan_rect().scaled(lift);
        if on {
            b = b.moved(self.bump_x.x, self.bump_y.x);
        }
        self.g.fill_rr(b, white(1.0));
        let label = self.rescan_label();
        if self.scan.is_some() {
            let lw = self.t.measure(&label, BTN);
            let x0 = b.cx() - (36.0 + 16.0 + lw) / 2.0;
            let s = self.secs();
            self.g
                .arc(x0 + 18.0, b.cy(), 15.0, 4.0, 0.0, 360.0, black(0.15));
            self.g.arc(
                x0 + 18.0,
                b.cy(),
                15.0,
                4.0,
                -90.0 + (s / 0.9).fract() * 360.0,
                90.0,
                black(1.0),
            );
            self.t.draw(
                &mut self.g,
                &label,
                BTN,
                x0 + 52.0,
                b.cy() - 20.0,
                black(1.0),
            );
        } else {
            self.t
                .draw_center(&mut self.g, &label, BTN, b.cx(), b.cy() - 20.0, black(1.0));
        }
        self.draw_ring();
        let a = if self.home.band == 0 {
            "Open"
        } else {
            "Add games"
        };
        self.hints(&[("Y", "Rescan"), ("A", a)]);
    }

    pub(super) fn back_to_home_from_lib(&mut self, shelf: usize) {
        self.go(Screen::Home);
        self.home_enter_shelf(shelf);
    }
}
