//! Library: one console's games as a grid of box art.

use super::{App, From, Screen, EDGE};
use crate::anim::{Fade, Spring, GLIDE};
use crate::art::Icon;
use crate::gfx::{black, hex, white, RR, W};
use crate::input::{Button, Press};
use crate::model::{sort_key, Shape, Shelf};
use crate::text::{self, Style};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const GRID_Y: f32 = 176.0;
const GAP_X: f32 = 32.0;
const GAP_Y: f32 = 88.0;
const LIFT: f32 = 0.05;
const CHIP: Style = Style {
    size: 22.0,
    line: 40.0,
    weight: 800,
    track: 0.0,
};

pub struct LibState {
    /// Index into the model's shelves.
    pub shelf: usize,
    games: Vec<usize>,
    focus: usize,
    /// First row in the top slot.
    top: usize,
    scroll: Spring,
    memory: HashMap<usize, usize>,
    slide: Spring,
    grid_in: Fade,
    letter: Option<(char, Instant)>,
    letter_fade: Fade,
}

impl LibState {
    pub fn new() -> LibState {
        LibState {
            shelf: 0,
            games: Vec::new(),
            focus: 0,
            top: 0,
            scroll: Spring::px(0.0, GLIDE),
            memory: HashMap::new(),
            slide: Spring::px(0.0, GLIDE),
            grid_in: Fade::new(1.0, 180.0, 120.0),
            letter: None,
            letter_fade: Fade::new(0.0, 120.0, 180.0),
        }
    }
}

fn first_letter(t: &str) -> char {
    sort_key(t)
        .chars()
        .next()
        .map(|c| {
            if c.is_ascii_alphabetic() {
                c.to_ascii_uppercase()
            } else {
                '#'
            }
        })
        .unwrap_or('#')
}

impl App {
    fn lib_shape(&self) -> Shape {
        self.m.shelf_shape(self.m.shelves()[self.lib.shelf])
    }

    fn lib_pitch(&self) -> (f32, f32, usize) {
        let (bw, bh) = self.lib_shape().size();
        (bw + GAP_X, bh + GAP_Y, self.lib_shape().cols())
    }

    fn lib_rect(&self, i: usize, target: bool) -> RR {
        let (bw, bh) = self.lib_shape().size();
        let (px, py, cols) = self.lib_pitch();
        let scroll = if target {
            self.lib.scroll.target
        } else {
            self.lib.scroll.x
        };
        let slide = if target { 0.0 } else { self.lib.slide.x };
        // Box art takes its own shape inside the cell, standing on the cell's bottom edge.
        let (w, h) = match self.lib.games.get(i).map(|&g| &self.m.games[g]) {
            Some(g) if g.art.cover != 0 && g.aspect.is_some() => {
                let a = g.aspect.unwrap_or(1.0).clamp(0.5, 2.0);
                if a > bw / bh {
                    (bw, (bw / a).round())
                } else {
                    ((bh * a).round(), bh)
                }
            }
            _ => (bw, bh),
        };
        RR::new(
            EDGE + (i % cols) as f32 * px + slide + (bw - w) / 2.0,
            GRID_Y + (i / cols) as f32 * py - scroll + bh - h,
            w,
            h,
            12.0,
        )
    }

    fn lib_load(&mut self, shelf_idx: usize) {
        let shelf = self.m.shelves()[shelf_idx];
        self.lib.shelf = shelf_idx;
        self.lib.games = self.m.shelf_games(shelf);
        let n = self.lib.games.len();
        self.lib.focus = self
            .lib
            .memory
            .get(&shelf_idx)
            .copied()
            .unwrap_or(0)
            .min(n.saturating_sub(1));
        let cols = self.lib_shape().cols();
        let row = self.lib.focus / cols;
        self.lib.top = row.saturating_sub(1);
        let py = self.lib_pitch().1;
        self.lib.scroll.jump(self.lib.top as f32 * py);
    }

    pub(super) fn lib_open(&mut self, shelf: Shelf) {
        let idx = self
            .m
            .shelves()
            .iter()
            .position(|&s| s == shelf)
            .unwrap_or(0);
        self.lib_load(idx);
        self.lib.slide.jump(0.0);
        self.lib.grid_in = Fade::new(1.0, 180.0, 120.0);
        self.go(Screen::Library);
        self.moved();
    }

    /// A tap: focuses the box under it. Some(true) if that already had the focus.
    pub(super) fn lib_tap(&mut self, x: f32, y: f32) -> Option<bool> {
        let i = (0..self.lib.games.len()).find(|&i| self.lib_rect(i, false).contains(x, y))?;
        let was = self.lib.focus == i;
        if !was {
            self.lib_focus(i);
        }
        Some(was)
    }

    fn lib_focus(&mut self, i: usize) {
        self.lib.focus = i;
        self.lib.memory.insert(self.lib.shelf, i);
        let cols = self.lib_shape().cols();
        let row = i / cols;
        if row > self.lib.top + 1 {
            self.lib.top = row - 1;
        } else if row < self.lib.top {
            self.lib.top = row;
        }
        let py = self.lib_pitch().1;
        self.lib.scroll.set(self.lib.top as f32 * py);
        self.moved();
    }

    pub(super) fn lib_press(&mut self, p: Press) {
        let n = self.lib.games.len();
        let cols = self.lib_shape().cols();
        let f = self.lib.focus;
        let edge = |app: &mut App| {
            if !p.repeat {
                app.bump(p.b);
            }
        };
        match p.b {
            Button::Left => {
                if n > 0 && f % cols > 0 {
                    self.lib_focus(f - 1);
                } else {
                    edge(self);
                }
            }
            Button::Right => {
                if f % cols + 1 < cols && f + 1 < n {
                    self.lib_focus(f + 1);
                } else {
                    edge(self);
                }
            }
            Button::Up => {
                if f >= cols {
                    self.lib_focus(f - cols);
                } else {
                    edge(self);
                }
            }
            Button::Down => {
                let last_row = n.saturating_sub(1) / cols;
                if n > 0 && f / cols < last_row {
                    // Onto a short last row: land on its last box.
                    self.lib_focus((f + cols).min(n - 1));
                } else {
                    edge(self);
                }
            }
            Button::L1 | Button::R1 if !p.repeat => {
                self.lib_switch(if p.b == Button::L1 { -1 } else { 1 })
            }
            Button::L2 | Button::R2 if n > 0 => {
                let g = &self.m.games;
                let cur = first_letter(&g[self.lib.games[f]].title);
                let target = if p.b == Button::R2 {
                    (f..n).find(|&i| first_letter(&g[self.lib.games[i]].title) > cur)
                } else {
                    let prev = (0..f)
                        .rev()
                        .map(|i| first_letter(&g[self.lib.games[i]].title))
                        .find(|&c| c < cur);
                    prev.and_then(|pc| {
                        (0..f).find(|&i| first_letter(&g[self.lib.games[i]].title) == pc)
                    })
                };
                match target {
                    Some(i) => {
                        let letter = first_letter(&self.m.games[self.lib.games[i]].title);
                        self.lib_focus(i);
                        self.lib.letter = Some((letter, self.now));
                        self.lib.letter_fade.set(true);
                    }
                    None => {
                        if !p.repeat {
                            self.bump(if p.b == Button::R2 {
                                Button::Down
                            } else {
                                Button::Up
                            });
                        }
                    }
                }
            }
            Button::Y if !p.repeat && n > 0 => {
                let g = self.lib.games[f];
                self.m.games[g].fav = !self.m.games[g].fav;
                self.m.save_data();
            }
            Button::A if !p.repeat && n > 0 => {
                let g = self.lib.games[f];
                self.detail_open(g, From::Library);
            }
            Button::X if !p.repeat => self.lib_sheet(),
            Button::B if !p.repeat => {
                let s = self.lib.shelf;
                self.back_to_home_from_lib(s);
            }
            _ => {}
        }
    }

    /// The shelf again after its sort or filter changed, keeping focus on the same game.
    pub(super) fn lib_reload(&mut self) {
        let keep = self.lib.games.get(self.lib.focus).copied();
        self.lib_load(self.lib.shelf);
        if let Some(i) = keep.and_then(|g| self.lib.games.iter().position(|&x| x == g)) {
            self.lib_focus(i);
            let py = self.lib_pitch().1;
            self.lib.scroll.jump(self.lib.top as f32 * py);
        } else {
            self.lib_focus(0);
        }
        self.ring_snap = true;
    }

    /// L1 / R1: the next console in Home's order that has games.
    fn lib_switch(&mut self, dir: i32) {
        let shelves = self.m.shelves();
        let mut i = self.lib.shelf as i32;
        loop {
            i += dir;
            if i < 0 || i >= shelves.len() as i32 {
                self.bump(if dir < 0 { Button::Left } else { Button::Right });
                return;
            }
            if !self.m.shelf_games(shelves[i as usize]).is_empty() {
                break;
            }
        }
        self.lib.memory.insert(self.lib.shelf, self.lib.focus);
        self.lib_load(i as usize);
        self.lib.slide.jump(120.0 * dir as f32);
        self.lib.slide.set(0.0);
        self.lib.grid_in = Fade::new(0.0, 180.0, 120.0);
        self.lib.grid_in.set(true);
        self.ring_snap = true;
        self.moved();
    }

    pub(super) fn lib_update(&mut self) {
        if self.lib.games.is_empty() {
            self.lifts.focus(None);
            self.ring_target = None;
            return;
        }
        let f = self.lib.focus;
        let g = self.lib.games[f];
        self.lifts.focus(Some(10_000 + g as u32));
        self.ring_target = Some(self.lib_rect(f, true).scaled(1.0 + LIFT));
        self.bd_want = Some(self.m.games[g].art);
    }

    pub(super) fn lib_step(&mut self, dt: f32) -> bool {
        let now = self.now;
        let l = &mut self.lib;
        // The letter stays up until 600 ms after the last jump, even if the screen changed.
        if let Some((_, at)) = l.letter {
            if now - at > Duration::from_millis(600) {
                l.letter_fade.set(false);
            }
        }
        let mut busy = l.scroll.step(dt);
        busy |= l.slide.step(dt);
        busy |= l.grid_in.step(dt);
        busy |= l.letter_fade.step(dt);
        if l.letter.is_some() {
            busy = true;
            if l.letter_fade.target == 0.0 && l.letter_fade.v == 0.0 {
                l.letter = None;
            }
        }
        busy
    }

    pub(super) fn lib_draw(&mut self) {
        let now = self.now;
        let base = self.g.alpha;
        let shelves = self.m.shelves();
        let shelf = shelves[self.lib.shelf];
        let name = self.m.shelf_name(shelf);
        let others = shelves
            .iter()
            .enumerate()
            .any(|(i, &s)| i != self.lib.shelf && !self.m.shelf_games(s).is_empty());

        // Grid, fading into the backdrop between y 796 and 1056.
        let shape = self.lib_shape();
        let (bw, _) = shape.size();
        let (_, py, cols) = self.lib_pitch();
        self.g.alpha = base * self.lib.grid_in.eased();
        self.g.vmask = Some((796.0, 1056.0));
        let first_row = (self.lib.scroll.x / py).floor().max(0.0) as usize;
        let n = self.lib.games.len();
        let (start, end) = ((first_row * cols).min(n), ((first_row + 4) * cols).min(n));
        let mut focused_name: Option<(String, RR)> = None;
        for i in start..end {
            let g = self.lib.games[i];
            let on = i == self.lib.focus;
            let lift = 1.0 + LIFT * self.lifts.get(10_000 + g as u32);
            let mut r = self.lib_rect(i, false).scaled(lift);
            if on {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            if r.y > 1080.0 || r.y + r.h < 0.0 {
                continue;
            }
            if !self.saver {
                self.g.shadow(r, 20.0, 40.0, 0.3);
            }
            let art = self.m.games[g].art;
            let base_r = self.lib_rect(i, true);
            let (aw, ah) = (
                (base_r.w * (1.0 + LIFT)).round() as u32,
                (base_r.h * (1.0 + LIFT)).round() as u32,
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
            self.g.stroke_rr(r, -1.5, 0.0, &|_, _| white(0.12));
            if self.m.games[g].fav {
                let b = RR::new(r.x + r.w - 12.0 - 44.0, r.y + 12.0, 44.0, 44.0, 22.0);
                self.g.fill_rr(b, black(0.35));
                self.g.stroke_rr(b, -1.0, 0.0, &|_, y| {
                    white(if y < b.y + 8.0 { 0.2 } else { 0.0 })
                });
                self.icon(Icon::Star, b.x + 10.0, b.y + 10.0, 24.0, hex(0xFFB547, 1.0));
            }
            if on {
                focused_name = Some((self.m.games[g].title.clone(), r));
            }
        }
        self.draw_ring();
        if let Some((t, r)) = focused_name {
            let max = bw + GAP_X + 40.0;
            let line = self
                .t
                .wrap(&t, text::LABEL, max, 1)
                .into_iter()
                .next()
                .unwrap_or_default();
            self.t.draw_center(
                &mut self.g,
                &line,
                text::LABEL,
                r.cx(),
                r.y + r.h + 24.0 - 6.0,
                white(1.0),
            );
        }
        self.g.vmask = None;
        self.g.alpha = base;

        if n == 0 {
            let msg = if shelf == Shelf::Favorites {
                "Press Y on any game to add it here."
            } else {
                "No games here yet."
            };
            self.t
                .draw_center(&mut self.g, msg, text::BODY, W / 2.0, 500.0, white(0.72));
        }

        // Scrollbar, only when the list is longer than a screen.
        let rows = n.div_ceil(cols);
        let content = rows as f32 * py;
        let view = 1080.0 - GRID_Y;
        if content > view {
            let max_scroll = ((rows.saturating_sub(2)) as f32 * py).max(1.0);
            let track = view - 40.0;
            let h = (view / content * track).max(48.0);
            let y = GRID_Y + (self.lib.scroll.x / max_scroll).clamp(0.0, 1.0) * (track - h);
            self.g.fill_rr(RR::new(1862.0, y, 4.0, h, 2.0), white(0.3));
        }

        // Header: L1, render, name, R1 in a glass pill.
        let nw = self.t.measure(name, text::TITLE_M);
        let chip_w = self.t.measure("L1", CHIP) + 28.0;
        let chips = if others { 2.0 * (chip_w + 20.0) } else { 0.0 };
        let w = 20.0 + chips + 86.0 + 20.0 + nw + 20.0;
        let hdr = RR::new(EDGE, 32.0, w, 80.0, 40.0);
        self.glass(hdr, false);
        let mut x = hdr.x + 20.0;
        if others {
            self.chip(x, hdr.cy(), "L1", chip_w);
            x += chip_w + 20.0;
        }
        self.shelf_art(
            self.lib.shelf,
            RR::new(x, hdr.cy() - 32.0, 86.0, 64.0, 0.0),
            false,
        );
        x += 86.0 + 20.0;
        self.t.draw(
            &mut self.g,
            name,
            text::TITLE_M,
            x,
            hdr.cy() - 28.0,
            white(1.0),
        );
        x += nw + 20.0;
        if others {
            self.chip(x, hdr.cy(), "R1", chip_w);
        }

        // Letter jump: the letter on a glass square, centered.
        if let Some((c, _)) = self.lib.letter {
            let e = self.lib.letter_fade.eased();
            self.g.alpha = base * e;
            let s =
                RR::new(W / 2.0 - 100.0, 540.0 - 100.0, 200.0, 200.0, 40.0).scaled(0.92 + 0.08 * e);
            self.glass(s, false);
            self.t.draw_center(
                &mut self.g,
                &c.to_string(),
                text::DISPLAY,
                s.cx(),
                s.cy() - 52.0,
                white(1.0),
            );
            self.g.alpha = base;
        }

        if n > 0 {
            let fav = self.m.games[self.lib.games[self.lib.focus]].fav;
            self.hints(&[
                ("Y", if fav { "Unfavorite" } else { "Favorite" }),
                ("X", "Options"),
                ("B", "Back"),
                ("A", "Open"),
            ]);
        } else {
            self.hints(&[("X", "Options"), ("B", "Back")]);
        }
    }
}
