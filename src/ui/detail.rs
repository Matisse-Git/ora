//! Game detail: sharp art on the right, a glass panel with the title, facts and actions.

use super::{App, From, Screen, EDGE};
use crate::art::Icon;
use crate::gfx::{black, hex, white, RR};
use crate::input::{Button, Press};
use crate::text;

const PANEL: (f32, f32, f32) = (EDGE, 290.0, 960.0);
const PAD: f32 = 56.0;
const BTN_H: f32 = 76.0;
const LIFT: f32 = 0.04;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Resume,
    StartOver,
    Play,
    /// Opens the Load slots; only when the game has saves.
    Saves,
    Favorite,
    More,
}

pub struct DetailState {
    pub(super) game: usize,
    from: From,
    focus: usize,
}

impl DetailState {
    pub fn new() -> DetailState {
        DetailState {
            game: 0,
            from: From::Library,
            focus: 0,
        }
    }
}

impl App {
    fn actions(&self) -> Vec<Action> {
        let g = self.detail.game;
        let mut v = if self.m.games[g].resume {
            vec![Action::Resume, Action::StartOver]
        } else {
            vec![Action::Play]
        };
        if !self.m.saves_newest(g).is_empty() {
            v.push(Action::Saves);
        }
        v.extend([Action::Favorite, Action::More]);
        v
    }

    pub(super) fn detail_open(&mut self, game: usize, from: From) {
        self.detail = DetailState {
            game,
            from,
            focus: 0,
        };
        self.bd_want = Some(self.m.games[game].art);
        self.go(Screen::Detail);
    }

    pub(super) fn detail_press(&mut self, p: Press) {
        if self.slots_open_now() {
            self.slots_press(p);
            return;
        }
        let acts = self.actions();
        let f = self.detail.focus;
        match p.b {
            Button::Left if f > 0 => self.detail.focus -= 1,
            Button::Right if f + 1 < acts.len() => self.detail.focus += 1,
            Button::Left | Button::Right | Button::Up | Button::Down => {
                if !p.repeat {
                    self.bump(p.b);
                }
            }
            Button::A if !p.repeat => match acts[f] {
                a @ (Action::Resume | Action::StartOver | Action::Play) => {
                    let g = self.detail.game;
                    let src = RR::new(480.0, 0.0, 1440.0, 1080.0, 0.0);
                    let state = (a == Action::Resume).then_some("resume");
                    self.play_launch(g, src, Screen::Detail, state);
                }
                Action::Saves => self.slots_open(true),
                Action::Favorite => {
                    let g = self.detail.game;
                    self.m.games[g].fav = !self.m.games[g].fav;
                    self.m.save_data();
                }
                Action::More => {
                    let g = self.detail.game;
                    self.game_sheet(g);
                }
            },
            Button::B if !p.repeat => match self.detail.from {
                From::Library => self.go(Screen::Library),
                From::Files => self.go(Screen::Files),
                From::Home | From::Quick => {
                    self.go(Screen::Home);
                    self.home_enter(false);
                }
            },
            _ => {}
        }
    }

    /// Button rects, left to right, 48 below the blurb.
    fn detail_layout(&mut self) -> (RR, Vec<(Action, RR)>, Vec<String>, Vec<String>) {
        let g = &self.m.games[self.detail.game];
        let (title, blurb) = (g.title.clone(), g.blurb.clone());
        let inner = PANEL.2 - PAD * 2.0;
        let tlines = self.t.wrap(&title, text::TITLE_XL, inner, 2);
        let blines = self.t.wrap(&blurb, text::BODY, inner, 3);
        let mut y = PANEL.1
            + PAD
            + tlines.len() as f32 * 88.0
            + 16.0
            + 40.0
            + 28.0
            + blines.len() as f32 * 46.0
            + 48.0;
        let mut x = PANEL.0 + PAD;
        let mut out = Vec::new();
        for a in self.actions() {
            let w = match a {
                Action::Resume => 40.0 + 24.0 + 14.0 + self.t.measure("Resume", text::LABEL) + 40.0,
                Action::Play => 40.0 + 24.0 + 14.0 + self.t.measure("Play", text::LABEL) + 40.0,
                Action::StartOver => 40.0 + self.t.measure("Start over", text::LABEL) + 40.0,
                Action::Saves => 40.0 + self.t.measure("Saves", text::LABEL) + 40.0,
                _ => BTN_H,
            };
            out.push((a, RR::new(x, y, w, BTN_H, BTN_H / 2.0)));
            x += w + 20.0;
        }
        y += BTN_H + PAD;
        let panel = RR::new(PANEL.0, PANEL.1, PANEL.2, y - PANEL.1, 40.0);
        (panel, out, tlines, blines)
    }

    /// A tap: focuses the button under it. Some(true) if that already had the focus.
    pub(super) fn detail_tap(&mut self, x: f32, y: f32) -> Option<bool> {
        if self.slots_open_now() {
            return self.slots_tap(x, y);
        }
        let (_, btns, _, _) = self.detail_layout();
        let i = btns.iter().position(|b| b.1.contains(x, y))?;
        let was = self.detail.focus == i;
        self.detail.focus = i;
        Some(was)
    }

    pub(super) fn detail_update(&mut self) {
        self.bd_want = Some(self.m.games[self.detail.game].art);
        if self.slots_ring() {
            return;
        }
        let (_, btns, _, _) = self.detail_layout();
        let f = self.detail.focus.min(btns.len() - 1);
        self.lifts.focus(Some(500 + f as u32));
        let rise = 24.0 * (1.0 - self.vis_detail.eased());
        self.ring_target = Some(btns[f].1.moved(0.0, rise).scaled(1.0 + LIFT));
    }

    pub(super) fn detail_step(&mut self, _dt: f32) -> bool {
        false
    }

    pub(super) fn detail_draw(&mut self) {
        let now = self.now;
        let base = self.g.alpha;
        let g = self.detail.game;
        let art = self.m.games[g].art;

        // Art: 1440 wide at the right edge, clear across its left half, at 68%.
        if let Some((tex, f)) = self.a.art(art, 1440, 1080, now) {
            self.g.grid(
                (480.0, 0.0, 1440.0, 1080.0),
                &[0.0, 0.5, 1.0],
                &[0.0, 1.0],
                6,
                Some((tex, [0.0, 0.0, 1.0, 1.0])),
                &|fx, _| [0.68, 0.68, 0.68, f * (fx / 0.5).min(1.0)],
            );
        }

        // The Load slots replace the panel: it fades out as they fade in.
        let sv = self.slots_shown();
        self.g.alpha = base * (1.0 - sv);
        let (panel, btns, tlines, blines) = self.detail_layout();
        let rise = 24.0 * (1.0 - self.vis_detail.eased());
        let panel = panel.moved(0.0, rise);
        self.glass(panel, false);
        let x = panel.x + PAD;
        let mut y = panel.y + PAD;
        for l in &tlines {
            self.t
                .draw(&mut self.g, l, text::TITLE_XL, x, y, white(1.0));
            y += 88.0;
        }
        let meta = self.m.meta(g);
        self.t
            .draw(&mut self.g, &meta, text::META, x, y + 16.0, white(0.72));
        y += 16.0 + 40.0 + 28.0;
        for l in &blines {
            self.t.draw(&mut self.g, l, text::BODY, x, y, white(1.0));
            y += 46.0;
        }

        let fav = self.m.games[g].fav;
        let focus = self.detail.focus.min(btns.len() - 1);
        for (i, (a, r)) in btns.iter().enumerate() {
            let lift = 1.0 + LIFT * self.lifts.get(500 + i as u32);
            let mut r = r.moved(0.0, rise).scaled(lift);
            if i == focus {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            let primary = matches!(a, Action::Resume | Action::Play);
            if primary {
                self.g.fill_rr(r, white(1.0));
            } else {
                self.g.fill_rr(r, white(0.12));
                let top = r.y;
                self.g.stroke_rr(r, -1.5, 0.0, &|_, y| {
                    white(if y < top + 10.0 { 0.2 } else { 0.0 })
                });
            }
            let cy = r.cy();
            match a {
                Action::Resume | Action::Play => {
                    let label = if *a == Action::Resume {
                        "Resume"
                    } else {
                        "Play"
                    };
                    let lw = self.t.measure(label, text::LABEL);
                    let x0 = r.cx() - (24.0 + 14.0 + lw) / 2.0;
                    self.icon(Icon::Play, x0 - 2.0, cy - 14.0, 28.0, black(1.0));
                    self.t.draw(
                        &mut self.g,
                        label,
                        text::LABEL,
                        x0 + 24.0 + 14.0,
                        cy - 20.0,
                        black(1.0),
                    );
                }
                Action::StartOver | Action::Saves => {
                    let label = if *a == Action::Saves { "Saves" } else { "Start over" };
                    self.t.draw_center(
                        &mut self.g,
                        label,
                        text::LABEL,
                        r.cx(),
                        cy - 20.0,
                        white(1.0),
                    );
                }
                Action::Favorite => {
                    let (ic, c) = if fav {
                        (Icon::Star, hex(0xFFB547, 1.0))
                    } else {
                        (Icon::StarLine, white(1.0))
                    };
                    self.icon(ic, r.cx() - 17.0, cy - 17.0, 34.0, c);
                }
                Action::More => self.icon(Icon::More, r.cx() - 17.0, cy - 17.0, 34.0, white(1.0)),
            }
        }
        if sv > 0.0 {
            self.g.alpha = base;
            self.g.fill_rr(RR::new(0.0, 0.0, 1920.0, 1080.0, 0.0), black(0.5 * sv));
            self.g.alpha = base * sv;
            self.slots_draw(24.0 * (1.0 - sv));
        }
        self.g.alpha = base;
        self.draw_ring();
        self.g.alpha = base;
        if self.slots_open_now() {
            self.slots_hints();
            return;
        }

        let label = match btns[focus].0 {
            Action::Resume => "Resume",
            Action::StartOver => "Start over",
            Action::Play => "Play",
            Action::Saves => "Saves",
            Action::Favorite => {
                if fav {
                    "Unfavorite"
                } else {
                    "Favorite"
                }
            }
            Action::More => "More",
        };
        self.hints(&[("B", "Back"), ("A", label)]);
    }
}
