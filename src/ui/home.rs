//! Home: hero art and title, the Continue row, and the console row.

use super::{row_scroll, App, From, Screen, EDGE};
use crate::anim::{Spring, GLIDE, SNAP};
use crate::art::Icon;
use crate::gfx::{black, hex, white, RR, W};
use crate::input::{Button, Press};
use crate::model::Shelf;
use crate::text;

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
        }
    }
}

fn top_rect(i: usize) -> RR {
    RR::new(EDGE + i as f32 * 80.0, TOP_Y, 64.0, 64.0, 32.0)
}

fn card_rect(i: usize, scroll: f32) -> RR {
    RR::new(
        EDGE + i as f32 * (CARD.0 + CARD_GAP) - scroll,
        CONT_Y,
        CARD.0,
        CARD.1,
        24.0,
    )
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

    fn home_rect(&self, band: usize, i: usize, target: bool) -> RR {
        let h = &self.home;
        let pick = |s: &Spring| if target { s.target } else { s.x };
        match band {
            0 => top_rect(i),
            1 => card_rect(i, pick(&h.cont_scroll)),
            _ => tile_rect(i, pick(&h.cons_scroll)),
        }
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
                0 if i == 0 => self.toast("Settings arrive in the next build"),
                0 => self.toast("Power options arrive in the next build"),
                1 => self.toast("Games can’t start yet"),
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
        let c = row_scroll(
            h.cont_scroll.target,
            h.idx[1],
            self.m.recent.len(),
            CARD.0,
            CARD_GAP,
        );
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
        let h = &mut self.home;
        let mut busy = h.cont_scroll.step(dt);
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
        busy
    }

    pub(super) fn home_draw(&mut self) {
        let now = self.now;
        let base = self.g.alpha;
        let ha = self.home.hero_a * self.home.hero_a * (3.0 - 2.0 * self.home.hero_a);

        // Hero: sharp art masked into the backdrop, or the focused console's render.
        match self.home.hero_shown {
            Some(Hero::Game(g)) => {
                let art = self.m.games[g].art;
                if let Some((tex, f)) = self.a.art(art, HERO.2 as u32, HERO.3 as u32, now) {
                    let a = ha * f;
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
            let mut r = card_rect(i, self.home.cont_scroll.x).scaled(lift);
            if r.x > W || r.x + r.w < 0.0 {
                continue;
            }
            if on {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            self.g
                .shadow(r, 20.0, 40.0, if self.saver { 0.0 } else { 0.3 });
            let art = self.m.games[g].art;
            let f = match self.a.art(art, 412, 309, now) {
                Some((tex, f)) => {
                    if f < 1.0 {
                        self.g.fill_rr(r, white(0.08));
                    }
                    self.g.tex_rr(tex, r, [0.0, 0.0, 1.0, 1.0], white(f));
                    f
                }
                None => {
                    self.g.fill_rr(r, white(0.08));
                    0.0
                }
            };
            let _ = f;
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
        let hints: &[(&str, &str)] = match self.home.band {
            1 => &[("X", "Options"), ("A", "Resume")],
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

    pub(super) fn back_to_home_from_lib(&mut self, shelf: usize) {
        self.go(Screen::Home);
        self.home_enter_shelf(shelf);
    }
}
