//! Springs and fades from the v4 motion spec.

#[derive(Clone, Copy, Debug)]
pub struct Cfg {
    pub k: f32,
    pub c: f32,
}

/// Focus moves, lifts and presses. About 200 ms.
pub const SNAP: Cfg = Cfg { k: 700.0, c: 41.0 };
/// Rows and grids scrolling, sheets. About 240 ms.
pub const GLIDE: Cfg = Cfg { k: 600.0, c: 49.0 };
/// Edge bumps. Overshoots on purpose.
pub const BOUNCE: Cfg = Cfg { k: 900.0, c: 30.0 };

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
    pub target: f32,
    pub cfg: Cfg,
    eps: f32,
}

impl Spring {
    /// For values measured in pixels.
    pub fn px(x: f32, cfg: Cfg) -> Spring {
        Spring {
            x,
            v: 0.0,
            target: x,
            cfg,
            eps: 0.05,
        }
    }

    /// For values between 0 and 1.
    pub fn unit(x: f32, cfg: Cfg) -> Spring {
        Spring {
            x,
            v: 0.0,
            target: x,
            cfg,
            eps: 0.0005,
        }
    }

    pub fn set(&mut self, t: f32) {
        self.target = t;
    }

    pub fn jump(&mut self, x: f32) {
        self.x = x;
        self.target = x;
        self.v = 0.0;
    }

    pub fn kick(&mut self, v: f32) {
        self.v += v;
    }

    /// Advances by `dt` seconds. Returns true while moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.at_rest() {
            self.x = self.target;
            self.v = 0.0;
            return false;
        }
        let mut left = dt.min(0.1);
        while left > 0.0 {
            let h = left.min(0.002);
            let a = -self.cfg.k * (self.x - self.target) - self.cfg.c * self.v;
            self.v += a * h;
            self.x += self.v * h;
            left -= h;
        }
        true
    }

    pub fn at_rest(&self) -> bool {
        (self.x - self.target).abs() < self.eps && self.v.abs() < self.eps * 10.0
    }
}

/// Linear fade in milliseconds; read through `eased()` for a soft start and end.
#[derive(Clone, Copy, Debug)]
pub struct Fade {
    pub v: f32,
    pub target: f32,
    pub in_ms: f32,
    pub out_ms: f32,
}

impl Fade {
    pub fn new(v: f32, in_ms: f32, out_ms: f32) -> Fade {
        Fade {
            v,
            target: v,
            in_ms,
            out_ms,
        }
    }

    pub fn set(&mut self, on: bool) {
        self.target = if on { 1.0 } else { 0.0 };
    }

    pub fn step(&mut self, dt: f32) -> bool {
        if self.v == self.target {
            return false;
        }
        if self.target > self.v {
            self.v = (self.v + dt * 1000.0 / self.in_ms.max(1.0)).min(self.target);
        } else {
            self.v = (self.v - dt * 1000.0 / self.out_ms.max(1.0)).max(self.target);
        }
        true
    }

    pub fn eased(&self) -> f32 {
        let t = self.v;
        t * t * (3.0 - 2.0 * t)
    }

    pub fn done(&self) -> bool {
        self.v == self.target
    }
}

/// A rounded rect whose every part glides on its own spring: the focus ring.
#[derive(Clone, Copy, Debug)]
pub struct RectSpring {
    pub x: Spring,
    pub y: Spring,
    pub w: Spring,
    pub h: Spring,
    pub r: Spring,
}

impl RectSpring {
    pub fn new(cfg: Cfg) -> RectSpring {
        let s = Spring::px(0.0, cfg);
        RectSpring {
            x: s,
            y: s,
            w: s,
            h: s,
            r: s,
        }
    }

    pub fn set(&mut self, rr: crate::gfx::RR) {
        self.x.set(rr.x);
        self.y.set(rr.y);
        self.w.set(rr.w);
        self.h.set(rr.h);
        self.r.set(rr.r);
    }

    pub fn jump(&mut self, rr: crate::gfx::RR) {
        self.x.jump(rr.x);
        self.y.jump(rr.y);
        self.w.jump(rr.w);
        self.h.jump(rr.h);
        self.r.jump(rr.r);
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let a = self.x.step(dt);
        let b = self.y.step(dt);
        let c = self.w.step(dt);
        let d = self.h.step(dt);
        let e = self.r.step(dt);
        a || b || c || d || e
    }

    pub fn get(&self) -> crate::gfx::RR {
        crate::gfx::RR::new(self.x.x, self.y.x, self.w.x, self.h.x, self.r.x)
    }
}
