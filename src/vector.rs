//! A tiny CPU rasterizer. Every shape is drawn from a signed distance, so edges come out
//! anti-aliased. Used for icons, placeholder game art and placeholder console renders.

#[derive(Clone, Copy, Debug)]
pub struct Rgba(pub f32, pub f32, pub f32, pub f32);

impl Rgba {
    pub const CLEAR: Rgba = Rgba(0.0, 0.0, 0.0, 0.0);

    pub fn hex(h: u32) -> Rgba {
        Rgba(
            ((h >> 16) & 255) as f32 / 255.0,
            ((h >> 8) & 255) as f32 / 255.0,
            (h & 255) as f32 / 255.0,
            1.0,
        )
    }

    pub fn scale(self, k: f32) -> Rgba {
        Rgba(
            (self.0 * k).min(1.0),
            (self.1 * k).min(1.0),
            (self.2 * k).min(1.0),
            self.3,
        )
    }

    /// Hue rotation with the same matrix as CSS `hue-rotate()`.
    pub fn hue(self, deg: f32) -> Rgba {
        if deg == 0.0 {
            return self;
        }
        let (s, c) = deg.to_radians().sin_cos();
        let m = [
            0.213 + c * 0.787 - s * 0.213,
            0.715 - c * 0.715 - s * 0.715,
            0.072 - c * 0.072 + s * 0.928,
            0.213 - c * 0.213 + s * 0.143,
            0.715 + c * 0.285 + s * 0.140,
            0.072 - c * 0.072 - s * 0.283,
            0.213 - c * 0.213 - s * 0.787,
            0.715 - c * 0.715 + s * 0.715,
            0.072 + c * 0.928 + s * 0.072,
        ];
        let (r, g, b) = (self.0, self.1, self.2);
        Rgba(
            (m[0] * r + m[1] * g + m[2] * b).clamp(0.0, 1.0),
            (m[3] * r + m[4] * g + m[5] * b).clamp(0.0, 1.0),
            (m[6] * r + m[7] * g + m[8] * b).clamp(0.0, 1.0),
            self.3,
        )
    }
}

/// Straight-alpha float image.
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 4]>,
}

impl Img {
    pub fn new(w: usize, h: usize) -> Img {
        Img {
            w,
            h,
            px: vec![[0.0; 4]; w * h],
        }
    }

    #[inline]
    pub fn blend(&mut self, x: usize, y: usize, c: Rgba, cov: f32) {
        let a = c.3 * cov;
        if a <= 0.0 {
            return;
        }
        let d = &mut self.px[y * self.w + x];
        let out = a + d[3] * (1.0 - a);
        if out <= 0.0 {
            return;
        }
        let keep = d[3] * (1.0 - a);
        d[0] = (c.0 * a + d[0] * keep) / out;
        d[1] = (c.1 * a + d[1] * keep) / out;
        d[2] = (c.2 * a + d[2] * keep) / out;
        d[3] = out;
    }

    /// Hard-edged horizontal bands. Each stop is (bottom edge as a fraction of the height, color).
    pub fn bands(&mut self, stops: &[(f32, Rgba)]) {
        for y in 0..self.h {
            let t = (y as f32 + 0.5) / self.h as f32;
            let c = stops
                .iter()
                .find(|s| t <= s.0)
                .map(|s| s.1)
                .unwrap_or(stops[stops.len() - 1].1);
            if c.3 <= 0.0 {
                continue;
            }
            for x in 0..self.w {
                self.blend(x, y, c, 1.0);
            }
        }
    }

    pub fn vgrad(&mut self, top: Rgba, bottom: Rgba) {
        for y in 0..self.h {
            let t = (y as f32 + 0.5) / self.h as f32;
            let c = Rgba(
                top.0 + (bottom.0 - top.0) * t,
                top.1 + (bottom.1 - top.1) * t,
                top.2 + (bottom.2 - top.2) * t,
                top.3 + (bottom.3 - top.3) * t,
            );
            for x in 0..self.w {
                self.blend(x, y, c, 1.0);
            }
        }
    }

    /// Fills wherever `sdf` (signed distance in pixels, negative inside) is below zero.
    pub fn fill_sdf(&mut self, bbox: (f32, f32, f32, f32), c: Rgba, sdf: impl Fn(f32, f32) -> f32) {
        let x0 = bbox.0.floor().max(0.0) as usize;
        let y0 = bbox.1.floor().max(0.0) as usize;
        let x1 = (bbox.2.ceil().max(0.0) as usize).min(self.w);
        let y1 = (bbox.3.ceil().max(0.0) as usize).min(self.h);
        for y in y0..y1 {
            for x in x0..x1 {
                let d = sdf(x as f32 + 0.5, y as f32 + 0.5);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, c, cov);
                }
            }
        }
    }

    pub fn disc(&mut self, cx: f32, cy: f32, r: f32, c: Rgba) {
        self.fill_sdf(
            (cx - r - 1.0, cy - r - 1.0, cx + r + 1.0, cy + r + 1.0),
            c,
            |x, y| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r,
        );
    }

    pub fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgba) {
        let m = rx.min(ry);
        self.fill_sdf(
            (cx - rx - 1.0, cy - ry - 1.0, cx + rx + 1.0, cy + ry + 1.0),
            c,
            |x, y| (((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2)).sqrt() * m - m,
        );
    }

    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba) {
        self.fill_sdf((x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0), c, |px, py| {
            sd_rrect(px, py, x, y, w, h, r)
        });
    }

    pub fn poly(&mut self, pts: &[(f32, f32)], c: Rgba) {
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in pts {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        self.fill_sdf((x0 - 1.0, y0 - 1.0, x1 + 1.0, y1 + 1.0), c, |x, y| {
            sd_poly(x, y, pts)
        });
    }

    /// Solid out to `r0`, fading to nothing at `r1`.
    pub fn radial(&mut self, cx: f32, cy: f32, r0: f32, r1: f32, c: Rgba) {
        let x0 = (cx - r1).floor().max(0.0) as usize;
        let y0 = (cy - r1).floor().max(0.0) as usize;
        let x1 = ((cx + r1).ceil().max(0.0) as usize).min(self.w);
        let y1 = ((cy + r1).ceil().max(0.0) as usize).min(self.h);
        for y in y0..y1 {
            for x in x0..x1 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let t = if d <= r0 {
                    1.0
                } else if d >= r1 {
                    0.0
                } else {
                    1.0 - (d - r0) / (r1 - r0)
                };
                if t > 0.0 {
                    self.blend(x, y, c, t * t * (3.0 - 2.0 * t));
                }
            }
        }
    }

    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.w * self.h * 4);
        for p in &self.px {
            out.push((p[0] * 255.0 + 0.5) as u8);
            out.push((p[1] * 255.0 + 0.5) as u8);
            out.push((p[2] * 255.0 + 0.5) as u8);
            out.push((p[3] * 255.0 + 0.5) as u8);
        }
        out
    }
}

pub fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (pax, pay, bax, bay) = (px - ax, py - ay, bx - ax, by - ay);
    let len = bax * bax + bay * bay;
    let h = if len > 0.0 {
        ((pax * bax + pay * bay) / len).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((pax - bax * h).powi(2) + (pay - bay * h).powi(2)).sqrt()
}

pub fn sd_rrect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0);
    let qx = (px - (x + w / 2.0)).abs() - (w / 2.0 - r);
    let qy = (py - (y + h / 2.0)).abs() - (h / 2.0 - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// Distance to an arc. Angles in degrees, y down, sweeping clockwise on screen.
pub fn sd_arc(px: f32, py: f32, cx: f32, cy: f32, r: f32, a0: f32, sweep: f32) -> f32 {
    let (dx, dy) = (px - cx, py - cy);
    let ang = dy.atan2(dx).to_degrees();
    let rel = (ang - a0).rem_euclid(360.0);
    if rel <= sweep {
        ((dx * dx + dy * dy).sqrt() - r).abs()
    } else {
        let e0 = (
            cx + r * a0.to_radians().cos(),
            cy + r * a0.to_radians().sin(),
        );
        let a1 = (a0 + sweep).to_radians();
        let e1 = (cx + r * a1.cos(), cy + r * a1.sin());
        let d0 = ((px - e0.0).powi(2) + (py - e0.1).powi(2)).sqrt();
        let d1 = ((px - e1.0).powi(2) + (py - e1.1).powi(2)).sqrt();
        d0.min(d1)
    }
}

pub fn sd_poly(px: f32, py: f32, pts: &[(f32, f32)]) -> f32 {
    let mut d = f32::MAX;
    let mut inside = false;
    let n = pts.len();
    for i in 0..n {
        let (ax, ay) = pts[i];
        let (bx, by) = pts[(i + 1) % n];
        d = d.min(sd_segment(px, py, ax, ay, bx, by));
        if (ay > py) != (by > py) && px < (bx - ax) * (py - ay) / (by - ay) + ax {
            inside = !inside;
        }
    }
    if inside {
        -d
    } else {
        d
    }
}

/// Icon primitives, in the icon's own view units.
pub enum Prim {
    /// Stroked line.
    Seg(f32, f32, f32, f32),
    /// Filled circle.
    Disc(f32, f32, f32),
    /// Stroked circle.
    Ring(f32, f32, f32),
    /// Stroked arc: center, radius, start angle, sweep (degrees).
    Arc(f32, f32, f32, f32, f32),
    /// Stroked rounded rectangle.
    RRect(f32, f32, f32, f32, f32),
    /// Filled polygon.
    Poly(Vec<(f32, f32)>),
    /// Stroked closed polygon.
    PolyLine(Vec<(f32, f32)>),
}

/// Rasterizes white icon shapes at `w`×`h` pixels. `stroke` is in view units.
pub fn icon(prims: &[Prim], vw: f32, stroke: f32, w: usize, h: usize) -> Img {
    let s = w as f32 / vw;
    let hs = stroke / 2.0;
    let mut img = Img::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (px, py) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            let mut d = f32::MAX;
            for p in prims {
                let pd = match p {
                    Prim::Seg(ax, ay, bx, by) => sd_segment(px, py, *ax, *ay, *bx, *by) - hs,
                    Prim::Disc(cx, cy, r) => ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r,
                    Prim::Ring(cx, cy, r) => {
                        (((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r).abs() - hs
                    }
                    Prim::Arc(cx, cy, r, a0, sw) => sd_arc(px, py, *cx, *cy, *r, *a0, *sw) - hs,
                    Prim::RRect(rx, ry, rw, rh, rr) => {
                        sd_rrect(px, py, *rx, *ry, *rw, *rh, *rr).abs() - hs
                    }
                    Prim::Poly(pts) => sd_poly(px, py, pts),
                    Prim::PolyLine(pts) => sd_poly(px, py, pts).abs() - hs,
                };
                d = d.min(pd);
            }
            let cov = (0.5 - d * s).clamp(0.0, 1.0);
            img.px[y * w + x] = [1.0, 1.0, 1.0, cov];
        }
    }
    img
}
