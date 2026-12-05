//! Drawing on top of SDL_Renderer. Everything is triangles sent through SDL_RenderGeometry,
//! with a one-pixel row of transparent vertices along every edge instead of MSAA.

use sdl2::pixels::PixelFormatEnum;
use sdl2::render::{BlendMode, Canvas, Texture, TextureCreator};
use sdl2::sys;
use sdl2::video::{Window, WindowContext};

/// Straight-alpha color, 0..1.
pub type Col = [f32; 4];

pub const W: f32 = 1920.0;
pub const H: f32 = 1080.0;

pub fn hex(h: u32, a: f32) -> Col {
    [
        ((h >> 16) & 255) as f32 / 255.0,
        ((h >> 8) & 255) as f32 / 255.0,
        (h & 255) as f32 / 255.0,
        a,
    ]
}

pub fn white(a: f32) -> Col {
    [1.0, 1.0, 1.0, a]
}

pub fn black(a: f32) -> Col {
    [0.0, 0.0, 0.0, a]
}

pub fn with_a(c: Col, a: f32) -> Col {
    [c[0], c[1], c[2], c[3] * a]
}

/// A rounded rectangle in logical (1920×1080) units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RR {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub r: f32,
}

impl RR {
    pub fn new(x: f32, y: f32, w: f32, h: f32, r: f32) -> RR {
        RR { x, y, w, h, r }
    }

    /// Scaled about its center.
    pub fn scaled(self, k: f32) -> RR {
        let (cx, cy) = (self.x + self.w / 2.0, self.y + self.h / 2.0);
        RR {
            x: cx - self.w * k / 2.0,
            y: cy - self.h * k / 2.0,
            w: self.w * k,
            h: self.h * k,
            r: self.r * k,
        }
    }

    pub fn moved(self, dx: f32, dy: f32) -> RR {
        RR {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }

    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }

    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
}

pub struct Gfx {
    pub canvas: Canvas<Window>,
    pub tc: TextureCreator<WindowContext>,
    /// Physical pixels per logical unit.
    pub scale: f32,
    /// Opacity applied to everything drawn.
    pub alpha: f32,
    /// Fades everything to clear between these two y positions (a vertical mask).
    pub vmask: Option<(f32, f32)>,
    /// Fades in from clear between these two y positions (the top edge of a scrolling list).
    pub vmask_top: Option<(f32, f32)>,
    verts: Vec<sys::SDL_Vertex>,
    idx: Vec<i32>,
    path: Vec<(f32, f32)>,
    /// On a panel mounted sideways, frames are drawn here at 1920×1080 and turned onto the
    /// screen by `rotate` degrees clockwise when presented.
    frame: Option<Texture>,
    rotate: f64,
}

impl Gfx {
    /// `rotate` is 0, 90, 180 or 270 degrees clockwise. Anything but 0 draws through a
    /// 1920×1080 texture; 0 relies on the canvas's logical size instead.
    pub fn new(mut canvas: Canvas<Window>, rotate: u32) -> Gfx {
        // Untextured geometry uses the draw blend mode, which defaults to none.
        canvas.set_blend_mode(BlendMode::Blend);
        let tc = canvas.texture_creator();
        let frame = if rotate % 360 != 0 {
            match tc.create_texture_target(PixelFormatEnum::ARGB8888, W as u32, H as u32) {
                Ok(mut t) => {
                    t.set_blend_mode(BlendMode::None);
                    Some(t)
                }
                Err(e) => {
                    eprintln!("ora: no render target, drawing unrotated: {e}");
                    None
                }
            }
        } else {
            None
        };
        let mut g = Gfx {
            canvas,
            tc,
            scale: 1.0,
            alpha: 1.0,
            vmask: None,
            vmask_top: None,
            verts: Vec::new(),
            idx: Vec::new(),
            path: Vec::new(),
            frame,
            rotate: (rotate % 360) as f64,
        };
        g.update_scale();
        g
    }

    pub fn update_scale(&mut self) {
        if self.frame.is_some() {
            // The frame texture is exactly 1920×1080.
            self.scale = 1.0;
            return;
        }
        let (w, h) = self.canvas.output_size().unwrap_or((1920, 1080));
        self.scale = (w as f32 / W).min(h as f32 / H).max(0.1);
    }

    /// Starts a frame: drawing goes to the frame texture when the screen is rotated.
    pub fn begin(&mut self) {
        if let Some(t) = &self.frame {
            // SAFETY: the texture was made by this canvas's renderer as a render target.
            unsafe {
                sys::SDL_SetRenderTarget(self.canvas.raw(), t.raw());
            }
        }
    }

    /// Ends a frame: turns the frame texture onto the screen if there is one. With `show`,
    /// it is also presented.
    pub fn finish(&mut self, show: bool) {
        if let Some(t) = &self.frame {
            // SAFETY: as in `begin`; null restores the window as the target.
            unsafe {
                sys::SDL_SetRenderTarget(self.canvas.raw(), std::ptr::null_mut());
            }
            let (ow, oh) = self.canvas.output_size().unwrap_or((1080, 1920));
            let quarter = self.rotate == 90.0 || self.rotate == 270.0;
            // The size the turned frame occupies on screen, fitted inside it.
            let (fw, fh) = if quarter { (H, W) } else { (W, H) };
            let k = (ow as f32 / fw).min(oh as f32 / fh);
            let (w, h) = (W * k, H * k);
            let dst = sdl2::rect::Rect::new(
                ((ow as f32 - w) / 2.0).round() as i32,
                ((oh as f32 - h) / 2.0).round() as i32,
                w.round() as u32,
                h.round() as u32,
            );
            self.canvas.set_draw_color(sdl2::pixels::Color::RGB(0, 0, 0));
            self.canvas.clear();
            let _ = self
                .canvas
                .copy_ex(t, None, Some(dst), self.rotate, None, false, false);
        }
        if show {
            self.canvas.present();
        }
    }

    /// Half a physical pixel, in logical units.
    fn hp(&self) -> f32 {
        0.5 / self.scale
    }

    pub fn texture(&self, w: u32, h: u32, rgba: &[u8]) -> Texture {
        let mut t = self
            .tc
            .create_texture_static(PixelFormatEnum::RGBA32, w.max(1), h.max(1))
            .expect("texture");
        t.update(None, rgba, (w * 4) as usize)
            .expect("texture upload");
        t.set_blend_mode(BlendMode::Blend);
        t
    }

    fn vx(&self, x: f32, y: f32, c: Col, u: f32, v: f32) -> sys::SDL_Vertex {
        let mut a = (c[3] * self.alpha).clamp(0.0, 1.0);
        if let Some((y0, y1)) = self.vmask {
            a *= (1.0 - (y - y0) / (y1 - y0)).clamp(0.0, 1.0);
        }
        if let Some((y0, y1)) = self.vmask_top {
            a *= ((y - y0) / (y1 - y0)).clamp(0.0, 1.0);
        }
        sys::SDL_Vertex {
            position: sys::SDL_FPoint { x, y },
            color: sys::SDL_Color {
                r: (c[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                g: (c[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                b: (c[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                a: (a * 255.0 + 0.5) as u8,
            },
            tex_coord: sys::SDL_FPoint { x: u, y: v },
        }
    }

    fn flush(&mut self, tex: Option<&Texture>) {
        if !self.idx.is_empty() {
            let t = tex.map_or(std::ptr::null_mut(), |t| t.raw());
            unsafe {
                sys::SDL_RenderGeometry(
                    self.canvas.raw(),
                    t,
                    self.verts.as_ptr(),
                    self.verts.len() as i32,
                    self.idx.as_ptr(),
                    self.idx.len() as i32,
                );
            }
        }
        self.verts.clear();
        self.idx.clear();
    }

    fn corner_steps(&self, r: f32) -> usize {
        (((r + 4.0) * self.scale * 0.3).ceil() as usize).clamp(3, 28)
    }

    fn rr_path(&mut self, s: RR, d: f32, n: usize) {
        self.path.clear();
        let r = s.r.min(s.w / 2.0).min(s.h / 2.0).max(0.0);
        let rr = (r + d).max(0.0);
        let centers = [
            (s.x + r, s.y + r, 180.0f32),
            (s.x + s.w - r, s.y + r, 270.0),
            (s.x + s.w - r, s.y + s.h - r, 0.0),
            (s.x + r, s.y + s.h - r, 90.0),
        ];
        for (cx, cy, a0) in centers {
            // When the offset eats the radius, push the corner out so straight edges stay put.
            let (ox, oy) = if r + d < 0.0 {
                let k = r + d;
                match a0 as i32 {
                    180 => (-k, -k),
                    270 => (k, -k),
                    0 => (k, k),
                    _ => (-k, k),
                }
            } else {
                (0.0, 0.0)
            };
            for i in 0..=n {
                let a = (a0 + 90.0 * i as f32 / n as f32).to_radians();
                self.path
                    .push((cx + ox + rr * a.cos(), cy + oy + rr * a.sin()));
            }
        }
    }

    /// Concentric rings around a rounded rect, at the given offsets, joined into strips.
    /// `col(ring, x, y)` colors each vertex. With `fill`, the innermost ring is filled too.
    fn rr_mesh(
        &mut self,
        s: RR,
        offsets: &[f32],
        fill: bool,
        col: &dyn Fn(usize, f32, f32) -> Col,
        tex: Option<(&Texture, [f32; 4])>,
    ) {
        if s.w <= 0.0 || s.h <= 0.0 {
            return;
        }
        let n = self.corner_steps(s.r);
        let uv = |x: f32, y: f32| -> (f32, f32) {
            match tex {
                // SDL refuses the whole draw if any coordinate leaves 0..1, and the edge fringe does.
                Some((_, m)) => (
                    (m[0] + (x - s.x) / s.w * (m[2] - m[0])).clamp(0.0, 1.0),
                    (m[1] + (y - s.y) / s.h * (m[3] - m[1])).clamp(0.0, 1.0),
                ),
                None => (0.0, 0.0),
            }
        };
        let base = self.verts.len() as i32;
        let mut m = 0;
        for (ri, &d) in offsets.iter().enumerate() {
            self.rr_path(s, d, n);
            m = self.path.len() as i32;
            for k in 0..self.path.len() {
                let (x, y) = self.path[k];
                let (u, v) = uv(x, y);
                let c = col(ri, x, y);
                let vtx = self.vx(x, y, c, u, v);
                self.verts.push(vtx);
            }
        }
        for ri in 0..offsets.len() as i32 - 1 {
            for k in 0..m {
                let k2 = (k + 1) % m;
                let a = base + ri * m + k;
                let b = base + ri * m + k2;
                let c = base + (ri + 1) * m + k;
                let d = base + (ri + 1) * m + k2;
                self.idx.extend_from_slice(&[a, b, c, b, d, c]);
            }
        }
        if fill {
            let (cx, cy) = (s.cx(), s.cy());
            let (u, v) = uv(cx, cy);
            let c = col(0, cx, cy);
            let center = self.verts.len() as i32;
            let vtx = self.vx(cx, cy, c, u, v);
            self.verts.push(vtx);
            for k in 0..m {
                self.idx
                    .extend_from_slice(&[center, base + k, base + (k + 1) % m]);
            }
        }
        self.flush(tex.map(|t| t.0));
    }

    pub fn fill_rr(&mut self, s: RR, c: Col) {
        if c[3] <= 0.0 {
            return;
        }
        let h = self.hp();
        self.rr_mesh(
            s,
            &[-h, h],
            true,
            &|ri, _, _| if ri == 0 { c } else { with_a(c, 0.0) },
            None,
        );
    }

    /// Clips drawing to a rect in logical units, or stops clipping.
    pub fn clip(&mut self, r: Option<(f32, f32, f32, f32)>) {
        let rect = r.map(|(x, y, w, h)| {
            sdl2::rect::Rect::new(x as i32, y as i32, w.max(1.0) as u32, h.max(1.0) as u32)
        });
        self.canvas.set_clip_rect(rect);
    }

    /// A rounded rect filled with a color that varies by y (a vertical gradient).
    pub fn fill_rr_v(&mut self, s: RR, col: &dyn Fn(f32) -> Col) {
        let h = self.hp();
        let y0 = s.y;
        let hh = s.h.max(1.0);
        self.rr_mesh(
            s,
            &[-h, h],
            true,
            &|ri, _, y| {
                let c = col(((y - y0) / hh).clamp(0.0, 1.0));
                if ri == 0 {
                    c
                } else {
                    with_a(c, 0.0)
                }
            },
            None,
        );
    }

    /// Texture mapped across the rect; `uv` is the source window (u0, v0, u1, v1) in 0..1.
    pub fn tex_rr(&mut self, tex: &Texture, s: RR, uv: [f32; 4], tint: Col) {
        if tint[3] <= 0.0 {
            return;
        }
        let h = self.hp();
        self.rr_mesh(
            s,
            &[-h, h],
            true,
            &|ri, _, _| if ri == 0 { tint } else { with_a(tint, 0.0) },
            Some((tex, uv)),
        );
    }

    /// A band between offsets `d0` and `d1` outside the edge (negative is inside).
    pub fn stroke_rr(&mut self, s: RR, d0: f32, d1: f32, col: &dyn Fn(f32, f32) -> Col) {
        let h = self.hp();
        let f = |ri: usize, x: f32, y: f32| {
            let c = col(x, y);
            if ri == 0 || ri == 3 {
                with_a(c, 0.0)
            } else {
                c
            }
        };
        self.rr_mesh(s, &[d0 - h, d0 + h, d1 - h, d1 + h], false, &f, None);
    }

    /// The focus ring: 4 wide, 6 out from the item.
    pub fn ring(&mut self, s: RR, c: Col) {
        if c[3] <= 0.0 {
            return;
        }
        self.stroke_rr(s, 6.0, 10.0, &|_, _| c);
    }

    /// A soft drop shadow like CSS `0 dy blur rgba(0,0,0,a)`.
    pub fn shadow(&mut self, s: RR, dy: f32, blur: f32, a: f32) {
        if a <= 0.0 {
            return;
        }
        let s = s.moved(0.0, dy);
        let offs = [-blur * 0.5, -blur * 0.2, blur * 0.15, blur * 0.5, blur];
        let alphas = [1.0, 0.82, 0.5, 0.18, 0.0];
        self.rr_mesh(s, &offs, true, &|ri, _, _| black(a * alphas[ri]), None);
    }

    /// Axis-aligned textured quad.
    pub fn tex_quad(&mut self, tex: &Texture, x: f32, y: f32, w: f32, h: f32, tint: Col) {
        self.tex_quad_uv(tex, x, y, w, h, [0.0, 0.0, 1.0, 1.0], tint);
    }

    pub fn tex_quad_uv(
        &mut self,
        tex: &Texture,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        uv: [f32; 4],
        tint: Col,
    ) {
        if tint[3] <= 0.0 {
            return;
        }
        let v = [
            self.vx(x, y, tint, uv[0], uv[1]),
            self.vx(x + w, y, tint, uv[2], uv[1]),
            self.vx(x + w, y + h, tint, uv[2], uv[3]),
            self.vx(x, y + h, tint, uv[0], uv[3]),
        ];
        self.verts.extend_from_slice(&v);
        self.idx.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        self.flush(Some(tex));
    }

    /// A grid of quads over (x, y, w, h). Grid lines fall on the given stops (fractions,
    /// 0 and 1 included), each interval split `sub` times. `col(fx, fy)` colors each vertex.
    pub fn grid(
        &mut self,
        rect: (f32, f32, f32, f32),
        xs: &[f32],
        ys: &[f32],
        sub: usize,
        tex: Option<(&Texture, [f32; 4])>,
        col: &dyn Fn(f32, f32) -> Col,
    ) {
        let split = |stops: &[f32]| -> Vec<f32> {
            let mut out = vec![stops[0]];
            for w in stops.windows(2) {
                for i in 1..=sub {
                    out.push(w[0] + (w[1] - w[0]) * i as f32 / sub as f32);
                }
            }
            out
        };
        let (gx, gy) = (split(xs), split(ys));
        let (x, y, w, h) = rect;
        for &fy in &gy {
            for &fx in &gx {
                let (u, v) = match tex {
                    Some((_, m)) => (m[0] + fx * (m[2] - m[0]), m[1] + fy * (m[3] - m[1])),
                    None => (0.0, 0.0),
                };
                let c = col(fx, fy);
                let vtx = self.vx(x + fx * w, y + fy * h, c, u, v);
                self.verts.push(vtx);
            }
        }
        let nx = gx.len() as i32;
        for j in 0..gy.len() as i32 - 1 {
            for i in 0..nx - 1 {
                let a = j * nx + i;
                self.idx
                    .extend_from_slice(&[a, a + 1, a + nx, a + 1, a + nx + 1, a + nx]);
            }
        }
        self.flush(tex.map(|t| t.0));
    }

    /// Soft ellipse: `c` at the center fading to clear at the edge.
    pub fn glow(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Col) {
        let n = 48;
        let base = self.verts.len() as i32;
        let v = self.vx(cx, cy, c, 0.0, 0.0);
        self.verts.push(v);
        for ring in 1..=3 {
            let t = ring as f32 / 3.0;
            let a = c[3] * (1.0 - t).powf(1.6);
            for i in 0..n {
                let ang = i as f32 / n as f32 * std::f32::consts::TAU;
                let v = self.vx(
                    cx + rx * t * ang.cos(),
                    cy + ry * t * ang.sin(),
                    with_a(c, if c[3] > 0.0 { a / c[3] } else { 0.0 }),
                    0.0,
                    0.0,
                );
                self.verts.push(v);
            }
        }
        for i in 0..n {
            let i2 = (i + 1) % n;
            self.idx
                .extend_from_slice(&[base, base + 1 + i, base + 1 + i2]);
            for ring in 0..2 {
                let a = base + 1 + ring * n + i;
                let b = base + 1 + ring * n + i2;
                self.idx.extend_from_slice(&[a, b, a + n, b, b + n, a + n]);
            }
        }
        self.flush(None);
    }

    /// A stroked arc `w` wide on radius `r`, from `a0` degrees (0 is right, 90 is down)
    /// over `sweep` degrees clockwise. Round caps unless it closes.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, w: f32, a0: f32, sweep: f32, c: Col) {
        if c[3] <= 0.0 || sweep.abs() < 0.01 {
            return;
        }
        let h = self.hp();
        let full = sweep.abs() >= 359.9;
        let per_turn = (r * self.scale * 0.8).clamp(32.0, 192.0);
        let n = ((sweep.abs() / 360.0 * per_turn).ceil() as usize).max(2);
        let radii = [
            (r - w / 2.0 - h).max(0.0),
            r - w / 2.0 + h,
            r + w / 2.0 - h,
            r + w / 2.0 + h,
        ];
        let base = self.verts.len() as i32;
        for i in 0..=n {
            let a = (a0 + sweep * i as f32 / n as f32).to_radians();
            let (s, co) = a.sin_cos();
            for (k, rr) in radii.iter().enumerate() {
                let col = if k == 0 || k == 3 { with_a(c, 0.0) } else { c };
                let v = self.vx(cx + rr * co, cy + rr * s, col, 0.0, 0.0);
                self.verts.push(v);
            }
        }
        for i in 0..n as i32 {
            for k in 0..3 {
                let a = base + i * 4 + k;
                let (b, c2) = (a + 1, a + 4);
                self.idx.extend_from_slice(&[a, b, c2, b, c2 + 1, c2]);
            }
        }
        self.flush(None);
        if !full {
            for t in [a0, a0 + sweep] {
                let a = t.to_radians();
                let (px, py) = (cx + r * a.cos(), cy + r * a.sin());
                self.fill_rr(RR::new(px - w / 2.0, py - w / 2.0, w, w, w / 2.0), c);
            }
        }
    }

    /// A bar filled from the left to `frac` of `track`, square at its right end, inside the
    /// track's rounded corners.
    pub fn bar_fill(&mut self, track: RR, frac: f32, c: Col) {
        let fw = track.w * frac.clamp(0.0, 1.0);
        if fw <= 0.5 {
            return;
        }
        let r = track.r;
        if fw >= 2.0 * r {
            self.fill_rr(RR::new(track.x, track.y, 2.0 * r, track.h, r), c);
            self.fill_rr(RR::new(track.x + r, track.y, fw - r, track.h, 0.0), c);
        } else {
            self.fill_rr(RR::new(track.x, track.y, fw, track.h, fw / 2.0), c);
        }
    }
}
