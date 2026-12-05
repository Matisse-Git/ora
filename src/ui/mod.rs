//! ora's screens. One `App` owns the renderer, the library and every screen's state;
//! each screen adds its own `impl App` block in its file.

mod detail;
mod home;
mod library;

use crate::anim::{Fade, RectSpring, Spring, BOUNCE, SNAP};
use crate::art::{ArtSpec, Icon};
use crate::assets::Assets;
use crate::gfx::{black, hex, white, Col, Gfx, H, RR, W};
use crate::input::{Button, Press};
use crate::model::Model;
use crate::platform;
use crate::text::{self, Text};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub use detail::DetailState;
pub use home::HomeState;
pub use library::LibState;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Home,
    Library,
    Detail,
}

/// Where the game detail was opened from, so B returns there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum From {
    Home,
    Library,
}

/// Lift springs for focusable things, keyed by an id each screen makes up.
#[derive(Default)]
pub struct Lifts {
    map: HashMap<u32, Spring>,
}

impl Lifts {
    pub fn focus(&mut self, id: Option<u32>) {
        for (k, s) in self.map.iter_mut() {
            s.set(if Some(*k) == id { 1.0 } else { 0.0 });
        }
        if let Some(id) = id {
            self.map
                .entry(id)
                .or_insert_with(|| Spring::unit(0.0, SNAP))
                .set(1.0);
        }
    }

    pub fn get(&self, id: u32) -> f32 {
        self.map.get(&id).map_or(0.0, |s| s.x)
    }

    fn step(&mut self, dt: f32) -> bool {
        let mut any = false;
        for s in self.map.values_mut() {
            any |= s.step(dt);
        }
        self.map.retain(|_, s| !(s.target == 0.0 && s.at_rest()));
        any
    }
}

pub struct App {
    pub g: Gfx,
    pub t: Text,
    pub a: Assets,
    pub m: Model,
    /// Battery saver: solid surfaces on true black, no blur.
    pub saver: bool,
    pub screen: Screen,
    now: Instant,
    vis_home: Fade,
    vis_lib: Fade,
    vis_detail: Fade,
    // Backdrop: the focused game's art, blurred. Cross-fades once focus rests.
    bd_cur: Option<ArtSpec>,
    bd_prev: Option<ArtSpec>,
    bd_want: Option<ArtSpec>,
    bd_mix: Fade,
    /// When focus last moved; the backdrop and hero wait 150 ms after it.
    moved_at: Instant,
    repeating: bool,
    ring: RectSpring,
    ring_target: Option<RR>,
    ring_snap: bool,
    bump_x: Spring,
    bump_y: Spring,
    lifts: Lifts,
    home: HomeState,
    lib: LibState,
    detail: DetailState,
    toast: Option<(String, Instant)>,
    toast_fade: Fade,
    clock: String,
    battery: u8,
    last_poll: Instant,
}

pub const HINT_H: f32 = 64.0;
pub const EDGE: f32 = 96.0;

impl App {
    pub fn new(g: Gfx, a: Assets) -> App {
        let now = Instant::now();
        let m = Model::fake();
        let first = m.games[m.recent[0]].art;
        let mut app = App {
            g,
            t: Text::new(),
            a,
            home: HomeState::new(),
            lib: LibState::new(),
            detail: DetailState::new(),
            m,
            saver: false,
            screen: Screen::Home,
            now,
            vis_home: Fade::new(1.0, 180.0, 120.0),
            vis_lib: Fade::new(0.0, 180.0, 120.0),
            vis_detail: Fade::new(0.0, 180.0, 120.0),
            bd_cur: None,
            bd_prev: None,
            bd_want: Some(first),
            bd_mix: Fade::new(1.0, 180.0, 180.0),
            moved_at: now,
            repeating: false,
            ring: RectSpring::new(SNAP),
            ring_target: None,
            ring_snap: true,
            bump_x: Spring::px(0.0, BOUNCE),
            bump_y: Spring::px(0.0, BOUNCE),
            lifts: Lifts::default(),
            toast: None,
            toast_fade: Fade::new(0.0, 180.0, 120.0),
            clock: platform::clock(),
            battery: platform::battery(),
            last_poll: now,
        };
        app.home_enter(true);
        app
    }

    /// Something visible moved: restart the 150 ms rest timer.
    fn moved(&mut self) {
        self.moved_at = self.now;
    }

    fn rested(&self) -> bool {
        !self.repeating && self.now - self.moved_at >= Duration::from_millis(150)
    }

    /// A press past the edge: everything focused nudges that way and springs back.
    fn bump(&mut self, b: Button) {
        let v = 420.0;
        match b {
            Button::Left => self.bump_x.kick(-v),
            Button::Right => self.bump_x.kick(v),
            Button::Up => self.bump_y.kick(-v),
            Button::Down => self.bump_y.kick(v),
            _ => {}
        }
    }

    pub fn toast(&mut self, s: &str) {
        self.toast = Some((s.to_string(), self.now));
        self.toast_fade.set(true);
    }

    fn go(&mut self, s: Screen) {
        self.screen = s;
        self.vis_home.set(s == Screen::Home);
        self.vis_lib.set(s == Screen::Library);
        self.vis_detail.set(s == Screen::Detail);
        self.ring_snap = true;
    }

    pub fn press(&mut self, p: Press) {
        if p.b == Button::Home {
            if self.screen != Screen::Home {
                self.go(Screen::Home);
                self.home_enter(false);
            }
            return;
        }
        match self.screen {
            Screen::Home => self.home_press(p),
            Screen::Library => self.lib_press(p),
            Screen::Detail => self.detail_press(p),
        }
    }

    /// Advances animations by `dt` seconds. Returns true while anything is still moving.
    pub fn update(&mut self, dt: f32, repeating: bool) -> bool {
        self.now = Instant::now();
        self.repeating = repeating;
        let mut busy = self.a.poll(&self.g);
        if self.now - self.last_poll > Duration::from_secs(5) {
            self.last_poll = self.now;
            self.clock = platform::clock();
            self.battery = platform::battery();
        }

        match self.screen {
            Screen::Home => self.home_update(),
            Screen::Library => self.lib_update(),
            Screen::Detail => self.detail_update(),
        }

        // Backdrop cross-fade.
        if let Some(want) = self.bd_want {
            let ready = self.a.want_backdrop(want);
            if self.bd_cur != Some(want) && self.rested() && ready && self.bd_mix.done() {
                self.bd_prev = self.bd_cur;
                self.bd_cur = Some(want);
                self.bd_mix = Fade::new(0.0, 180.0, 180.0);
                self.bd_mix.set(true);
            }
        }
        for s in [self.bd_cur, self.bd_prev].into_iter().flatten() {
            self.a.want_backdrop(s);
        }
        busy |= self.bd_mix.step(dt);
        if self.bd_mix.done() && self.bd_prev.is_some() && self.bd_mix.v >= 1.0 {
            self.bd_prev = None;
        }

        // Focus ring.
        if let Some(t) = self.ring_target {
            if self.ring_snap {
                self.ring.jump(t);
                self.ring_snap = false;
            } else {
                self.ring.set(t);
            }
        }
        busy |= self.ring.step(dt);
        busy |= self.bump_x.step(dt);
        busy |= self.bump_y.step(dt);
        busy |= self.lifts.step(dt);
        busy |= self.vis_home.step(dt);
        busy |= self.vis_lib.step(dt);
        busy |= self.vis_detail.step(dt);
        busy |= self.home_step(dt);
        busy |= self.lib_step(dt);
        busy |= self.detail_step(dt);

        if let Some((_, at)) = &self.toast {
            if self.now - *at > Duration::from_millis(2400) {
                self.toast_fade.set(false);
            }
            busy = true;
        }
        busy |= self.toast_fade.step(dt);
        if self.toast_fade.v == 0.0 && self.toast_fade.target == 0.0 {
            self.toast = None;
        }
        // Wait for art still decoding, and while the backdrop waits on the rest timer.
        busy || self.a.busy()
            || self.a.fading(self.now)
            || (self.bd_want != self.bd_cur && self.bd_want.is_some())
    }

    pub fn draw(&mut self, present: bool) {
        self.g
            .canvas
            .set_draw_color(sdl2::pixels::Color::RGB(0, 0, 0));
        self.g.canvas.clear();
        self.g.alpha = 1.0;
        self.draw_backdrop();

        let (vh, vl, vd) = (
            self.vis_home.eased(),
            self.vis_lib.eased(),
            self.vis_detail.eased(),
        );
        if vh > 0.0 {
            self.g.alpha = vh;
            self.home_draw();
        }
        if vl > 0.0 {
            self.g.alpha = vl;
            self.lib_draw();
        }
        if vd > 0.0 {
            self.g.alpha = vd;
            self.detail_draw();
        }
        self.g.alpha = 1.0;
        self.status();
        self.draw_toast();
        self.t.end_frame();
        self.a.end_frame();
        if present {
            self.g.canvas.present();
        }
    }

    fn draw_backdrop(&mut self) {
        if self.saver {
            return;
        }
        let mix = self.bd_mix.eased();
        if let Some(p) = self.bd_prev {
            if let Some(t) = self.a.backdrop_tex(p) {
                self.g.tex_quad(t, 0.0, 0.0, W, H, white(1.0));
            }
        }
        if let Some(c) = self.bd_cur {
            if let Some(t) = self.a.backdrop_tex(c) {
                let a = if self.bd_prev.is_some() { mix } else { 1.0 };
                self.g.tex_quad(t, 0.0, 0.0, W, H, white(a));
            }
        }
    }

    /// The blurred backdrop, clipped to `s`: what glass shows through.
    fn frost(&mut self, s: RR) {
        let uv = [s.x / W, s.y / H, (s.x + s.w) / W, (s.y + s.h) / H];
        let mix = self.bd_mix.eased();
        let mut drew = false;
        if let Some(p) = self.bd_prev {
            if let Some(t) = self.a.backdrop_tex(p) {
                self.g.tex_rr(t, s, uv, white(1.0));
                drew = true;
            }
        }
        if let Some(c) = self.bd_cur {
            if let Some(t) = self.a.backdrop_tex(c) {
                let a = if self.bd_prev.is_some() { mix } else { 1.0 };
                self.g.tex_rr(t, s, uv, white(a));
                drew = true;
            }
        }
        if !drew {
            self.g.fill_rr(s, black(1.0));
        }
    }

    /// v4 glass. `on` brightens it for the focused thing.
    pub fn glass(&mut self, s: RR, on: bool) {
        if self.saver {
            self.g
                .fill_rr(s, hex(if on { 0x2A2A2F } else { 0x222226 }, 1.0));
            if on {
                self.g.stroke_rr(s, -1.5, 0.0, &|_, _| hex(0x3A3A40, 1.0));
            }
            return;
        }
        let (dy, blur, sa) = if on {
            (24.0, 56.0, 0.36)
        } else {
            (20.0, 48.0, 0.28)
        };
        self.g.shadow(s, dy, blur, sa);
        self.frost(s);
        self.g.fill_rr(s, white(if on { 0.18 } else { 0.08 }));
        self.glass_edge(
            s,
            if on { 0.38 } else { 0.22 },
            if on { 0.18 } else { 0.10 },
        );
    }

    /// Glass in a row without focus: no edges, no shadow, white 5%.
    pub fn glass_quiet(&mut self, s: RR) {
        if self.saver {
            self.g.fill_rr(s, hex(0x17171A, 1.0));
            return;
        }
        self.frost(s);
        self.g.fill_rr(s, white(0.05));
    }

    /// The dark glass of sheets and dialogs (Quick menu, low battery).
    #[allow(dead_code)]
    pub fn sheet(&mut self, s: RR) {
        if self.saver {
            self.g.fill_rr(s, hex(0x17171A, 1.0));
            self.g.stroke_rr(s, -1.5, 0.0, &|_, _| hex(0x2A2A2F, 1.0));
            return;
        }
        self.g.shadow(s, 32.0, 80.0, 0.4);
        self.frost(s);
        self.g
            .fill_rr(s, [20.0 / 255.0, 20.0 / 255.0, 24.0 / 255.0, 0.5]);
        self.glass_edge(s, 0.2, 0.08);
    }

    /// A 1.5 px inner hairline, brighter along the top.
    fn glass_edge(&mut self, s: RR, top: f32, side: f32) {
        let reach = s.r.clamp(8.0, 24.0);
        let y0 = s.y;
        let both = 1.0 - (1.0 - top) * (1.0 - side);
        self.g.stroke_rr(s, -1.5, 0.0, &|_, y| {
            let t = ((y - y0) / reach).clamp(0.0, 1.0);
            white(both + (side - both) * t)
        });
    }

    pub fn icon(&mut self, i: Icon, x: f32, y: f32, size: f32, c: Col) {
        let px = (size * self.g.scale).round().max(4.0) as u32;
        let tex = self.a.icon(&self.g, i, px);
        self.g.tex_quad(tex, x, y, size, size, c);
    }

    /// A white button glyph: a 40 circle, or a pill for two letters.
    fn glyph(&mut self, x: f32, cy: f32, label: &str) -> f32 {
        let tw = self.t.measure(label, text::GLYPH);
        let w = if label.chars().count() > 1 {
            (tw + 24.0).max(40.0)
        } else {
            40.0
        };
        self.g
            .fill_rr(RR::new(x, cy - 20.0, w, 40.0, 20.0), white(0.88));
        self.t.draw_center(
            &mut self.g,
            label,
            text::GLYPH,
            x + w / 2.0,
            cy - 14.0,
            black(1.0),
        );
        w
    }

    /// The hint bar, bottom right: glyph and label per hint, in order.
    pub fn hints(&mut self, items: &[(&str, &str)]) {
        if items.is_empty() {
            return;
        }
        let mut widths = Vec::new();
        let mut total = 12.0 + 28.0;
        for (i, (g, l)) in items.iter().enumerate() {
            let gw = if g.chars().count() > 1 {
                (self.t.measure(g, text::GLYPH) + 24.0).max(40.0)
            } else {
                40.0
            };
            let lw = self.t.measure(l, text::CAPTION);
            widths.push(gw + 12.0 + lw);
            total += gw + 12.0 + lw + if i > 0 { 32.0 } else { 0.0 };
        }
        let x0 = W - EDGE - total;
        let y = H - 28.0 - HINT_H;
        self.glass(RR::new(x0, y, total, HINT_H, 32.0), false);
        let mut x = x0 + 12.0;
        for (i, (g, l)) in items.iter().enumerate() {
            let gw = self.glyph(x, y + 32.0, g);
            self.t.draw(
                &mut self.g,
                l,
                text::CAPTION,
                x + gw + 12.0,
                y + 14.0,
                white(1.0),
            );
            x += widths[i] + 32.0;
        }
    }

    /// Wi-Fi, battery and clock in a glass pill at the top right.
    fn status(&mut self) {
        let clock = self.clock.clone();
        let tw = self.t.measure(&clock, text::CLOCK);
        let w = 28.0 + 32.0 + 20.0 + 44.0 + 20.0 + tw + 28.0;
        let (x, y) = (W - EDGE - w, 40.0);
        self.glass(RR::new(x, y, w, 64.0, 32.0), false);
        let wifi = if platform::wifi_connected() {
            Icon::Wifi
        } else {
            Icon::WifiOff
        };
        self.icon(wifi, x + 28.0, y + 16.0, 32.0, white(1.0));
        let (bx, by) = (x + 80.0, y + 20.0);
        let low = self.battery <= 10;
        let c = if low { hex(0xFF6A5C, 1.0) } else { white(1.0) };
        self.g.stroke_rr(
            RR::new(bx + 1.25, by + 1.25, 37.5, 21.5, 6.5),
            -1.25,
            1.25,
            &|_, _| c,
        );
        self.g
            .fill_rr(RR::new(bx + 40.5, by + 8.0, 2.5, 8.0, 1.25), c);
        let fill = (self.battery as f32 * 0.305).max(3.0);
        self.g
            .fill_rr(RR::new(bx + 5.0, by + 5.0, fill, 14.0, 3.5), c);
        self.t.draw(
            &mut self.g,
            &clock,
            text::CLOCK,
            bx + 64.0,
            y + 12.0,
            white(1.0),
        );
    }

    fn draw_toast(&mut self) {
        let Some((msg, _)) = self.toast.clone() else {
            return;
        };
        let e = self.toast_fade.eased();
        if e <= 0.0 {
            return;
        }
        let tw = self.t.measure(&msg, text::LABEL);
        let w = tw + 64.0;
        let y = 40.0 - 16.0 * (1.0 - e);
        self.g.alpha = e;
        self.glass(RR::new((W - w) / 2.0, y, w, 64.0, 32.0), false);
        self.t.draw(
            &mut self.g,
            &msg,
            text::LABEL,
            (W - tw) / 2.0,
            y + 12.0,
            white(1.0),
        );
        self.g.alpha = 1.0;
    }

    /// Draws the ring at its glide position, nudged by any bump.
    fn draw_ring(&mut self) {
        if self.ring_target.is_none() {
            return;
        }
        let r = self.ring.get().moved(self.bump_x.x, self.bump_y.x);
        self.g.ring(r, white(1.0));
    }

    pub fn toggle_saver(&mut self) {
        self.saver = !self.saver;
        self.toast(if self.saver {
            "Battery saver on"
        } else {
            "Battery saver off"
        });
    }
}

/// Moves a scroll offset so the item after the focused one stays whole, and the one before.
pub fn row_scroll(cur: f32, f: usize, n: usize, w: f32, gap: f32) -> f32 {
    if n == 0 {
        return 0.0;
    }
    let left = |i: usize| EDGE + i as f32 * (w + gap);
    let lo = left(f.saturating_sub(1));
    let hi = left((f + 1).min(n - 1)) + w;
    let mut s = cur;
    if hi - s > W - EDGE {
        s = hi - (W - EDGE);
    }
    if lo - s < EDGE {
        s = lo - EDGE;
    }
    s.max(0.0)
}
