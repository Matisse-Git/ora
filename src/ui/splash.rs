//! Boot: the ring draws itself, the wordmark rises, the backdrop blooms, and the ring
//! glides onto Home's first focus, where it becomes the focus ring.

use super::{App, Screen};
use crate::anim::{Spring, GLIDE, SNAP};
use crate::gfx::{white, RR};
use crate::text;
use std::time::{Duration, Instant};

const CX: f32 = 960.0;
const CY: f32 = 466.0;
const R: f32 = 57.0;
const STROKE: f32 = 30.0;
const WORD_Y: f32 = 582.0;

pub struct Splash {
    t0: Instant,
    scale: Spring,
    morph: Spring,
    exit_at: Option<Instant>,
    shown: bool,
}

/// CSS cubic-bezier(x1, y1, x2, y2) at `x`.
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let f = |t: f32, a: f32, b: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let mut t = x;
    for _ in 0..8 {
        let dx = f(t, x1, x2) - x;
        let d = {
            let u = 1.0 - t;
            3.0 * u * u * x1 + 6.0 * u * t * (x2 - x1) + 3.0 * t * t * (1.0 - x2)
        };
        if d.abs() < 1e-5 {
            break;
        }
        t = (t - dx / d).clamp(0.0, 1.0);
    }
    f(t, y1, y2)
}

fn ms(d: Duration) -> f32 {
    d.as_secs_f32() * 1000.0
}

impl App {
    pub(super) fn splash_start(&mut self) {
        self.splash = Some(Splash {
            t0: self.now,
            scale: Spring::unit(0.92, SNAP),
            morph: Spring::unit(0.0, GLIDE),
            exit_at: None,
            shown: false,
        });
        self.vis_home.set(false);
        self.vis_lib.set(false);
        self.vis_detail.set(false);
        self.vis_settings.set(false);
        self.vis_play.set(false);
        self.vis_status.set(false);
        self.vis_home.v = 0.0;
        self.vis_status.v = 0.0;
    }

    /// 0 until the bloom at 1100 ms, then up over 300 ms. Reduce transparency skips it.
    pub(super) fn splash_bloom(&self) -> f32 {
        match &self.splash {
            Some(s) => {
                let t = ms(self.now - s.t0);
                let e = ((t - 1100.0) / 300.0).clamp(0.0, 1.0);
                e * e * (3.0 - 2.0 * e)
            }
            None => 1.0,
        }
    }

    pub(super) fn splash_step(&mut self, dt: f32) -> bool {
        let ready = self.saver
            || self.m.games.is_empty()
            || (self.bd_cur.is_some() && !self.a.busy());
        let now = self.now;
        let Some(s) = &mut self.splash else {
            return false;
        };
        let t = ms(now - s.t0);
        if t >= 400.0 {
            s.scale.set(1.0);
        }
        s.scale.step(dt);
        // Never before 1400, and not until Home is ready (4 s at most).
        if s.exit_at.is_none() && t >= 1400.0 && (ready || t > 4000.0) {
            s.exit_at = Some(now);
            s.morph.set(1.0);
        }
        let mut show = false;
        let mut done = false;
        if let Some(e) = s.exit_at {
            if !s.shown && now - e >= Duration::from_millis(60) {
                s.shown = true;
                show = true;
            }
            s.morph.step(dt);
            done = s.shown && s.morph.at_rest() && s.morph.x > 0.99;
        }
        if show {
            self.vis_home.set(self.screen == Screen::Home);
            self.vis_status.set(true);
        }
        if done {
            self.splash = None;
            self.ring_snap = true;
            crate::platform::log_stats("home ready");
        }
        true
    }

    pub(super) fn splash_draw(&mut self) {
        let Some(s) = &self.splash else {
            return;
        };
        let now = self.now;
        let t = ms(now - s.t0);
        let sc = s.scale.x;
        let u = s.morph.x;
        let exit = s.exit_at.map_or(0.0, |e| ms(now - e));
        self.g.alpha = 1.0;

        // The ring: drawn clockwise from 12 o'clock over 600 ms, then a closed stroke
        // that glides onto the focus.
        let p = bezier(0.65, 0.0, 0.35, 1.0, t / 600.0);
        if p < 1.0 {
            self.g.arc(
                CX,
                CY,
                R * sc,
                STROKE * sc,
                -90.0,
                360.0 * p,
                white(1.0),
            );
        } else {
            let circle = RR::new(CX - R * sc, CY - R * sc, 2.0 * R * sc, 2.0 * R * sc, R * sc);
            let band = match self.ring_target {
                Some(f) => RR::new(f.x - 8.0, f.y - 8.0, f.w + 16.0, f.h + 16.0, f.r + 8.0),
                None => circle,
            };
            let l = |a: f32, b: f32| a + (b - a) * u;
            let path = RR::new(
                l(circle.x, band.x),
                l(circle.y, band.y),
                l(circle.w, band.w),
                l(circle.h, band.h),
                l(circle.r, band.r),
            );
            let w = l(STROKE * sc, 4.0);
            self.g
                .stroke_rr(path, -w / 2.0, w / 2.0, &|_, _| white(1.0));
        }

        // Wordmark: in from 560 ms over 400 ms, rising 12 px; out in 120 ms at the exit.
        let e = ((t - 560.0) / 400.0).clamp(0.0, 1.0);
        let e = e * e * (3.0 - 2.0 * e);
        let out = 1.0 - (exit / 120.0).clamp(0.0, 1.0);
        let a = e * out;
        if a > 0.0 {
            self.t.draw_center(
                &mut self.g,
                "ora",
                text::DISPLAY,
                CX,
                WORD_Y + 12.0 * (1.0 - e),
                white(a),
            );
        }
    }
}
