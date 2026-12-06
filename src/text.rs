//! Figtree text. Each string is rasterized once per style into a white texture and cached;
//! color comes from vertex tint.

use crate::gfx::{Col, Gfx};
use ab_glyph::{point, Font, FontRef, GlyphId, PxScale, VariableFont};
use sdl2::render::Texture;
use std::collections::HashMap;

static FIGTREE: &[u8] = include_bytes!("../assets/fonts/Figtree-VariableFont_wght.ttf");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub size: f32,
    pub line: f32,
    pub weight: u16,
    pub track: f32,
}

const fn st(size: f32, line: f32, weight: u16, track: f32) -> Style {
    Style {
        size,
        line,
        weight,
        track,
    }
}

pub const DISPLAY: Style = st(96.0, 104.0, 700, -3.0);
pub const TITLE_XL: Style = st(80.0, 88.0, 800, -1.5);
pub const TITLE_L: Style = st(64.0, 72.0, 800, -1.0);
pub const TITLE_M: Style = st(48.0, 56.0, 800, -0.5);
#[allow(dead_code)]
pub const TITLE_S: Style = st(40.0, 48.0, 800, 0.0);
pub const BODY: Style = st(34.0, 46.0, 500, 0.0);
pub const LABEL: Style = st(30.0, 40.0, 700, 0.0);
pub const META: Style = st(30.0, 40.0, 600, 0.0);
pub const CAPTION: Style = st(28.0, 36.0, 600, 0.0);
/// The black letter inside a button glyph.
pub const GLYPH: Style = st(22.0, 28.0, 800, 0.0);
pub const CLOCK: Style = st(30.0, 40.0, 600, 0.0);

#[derive(Hash, PartialEq, Eq, Clone)]
struct Key {
    s: String,
    size: u32,
    line: u32,
    weight: u16,
    track: i32,
}

impl Key {
    fn new(s: &str, st: Style) -> Key {
        Key {
            s: s.to_string(),
            size: st.size.to_bits(),
            line: st.line.to_bits(),
            weight: st.weight,
            track: (st.track * 100.0) as i32,
        }
    }
}

struct Entry {
    tex: Texture,
    /// Logical size of the texture, and the left padding.
    w: f32,
    h: f32,
    pad: f32,
    used: u64,
}

pub struct Text {
    fonts: Vec<(u16, FontRef<'static>)>,
    cache: HashMap<Key, Entry>,
    widths: HashMap<Key, f32>,
    frame: u64,
    scale: f32,
}

impl Text {
    pub fn new() -> Text {
        let mut fonts = Vec::new();
        for w in [500u16, 600, 700, 800] {
            let mut f = FontRef::try_from_slice(FIGTREE).expect("Figtree font");
            f.set_variation(b"wght", w as f32);
            fonts.push((w, f));
        }
        Text {
            fonts,
            cache: HashMap::new(),
            widths: HashMap::new(),
            frame: 0,
            scale: 1.0,
        }
    }

    fn font(&self, weight: u16) -> &FontRef<'static> {
        let mut best = &self.fonts[0];
        for f in &self.fonts {
            if (f.0 as i32 - weight as i32).abs() < (best.0 as i32 - weight as i32).abs() {
                best = f;
            }
        }
        &best.1
    }

    /// Glyph positions in pixels at `scale`, and the advance width.
    fn layout(&self, s: &str, st: Style, scale: f32) -> (Vec<(GlyphId, f32)>, f32) {
        let f = self.font(st.weight);
        let k = st.size * scale / f.units_per_em().unwrap_or(1000.0);
        let mut pen = 0.0;
        let mut prev: Option<GlyphId> = None;
        let mut out = Vec::with_capacity(s.len());
        for ch in s.chars() {
            let id = f.glyph_id(ch);
            if let Some(p) = prev {
                pen += f.kern_unscaled(p, id) * k;
            }
            out.push((id, pen));
            pen += f.h_advance_unscaled(id) * k + st.track * scale;
            prev = Some(id);
        }
        if !out.is_empty() {
            pen -= st.track * scale;
        }
        (out, pen)
    }

    pub fn measure(&mut self, s: &str, st: Style) -> f32 {
        let key = Key::new(s, st);
        if let Some(w) = self.widths.get(&key) {
            return *w;
        }
        let w = self.layout(s, st, 1.0).1;
        self.widths.insert(key, w);
        w
    }

    fn entry(&mut self, g: &Gfx, s: &str, st: Style) -> &mut Entry {
        if g.scale != self.scale {
            self.cache.clear();
            self.scale = g.scale;
        }
        let key = Key::new(s, st);
        if !self.cache.contains_key(&key) {
            let scale = g.scale;
            let (glyphs, adv) = self.layout(s, st, scale);
            let f = self.font(st.weight);
            let upem = f.units_per_em().unwrap_or(1000.0);
            let k = st.size * scale / upem;
            let px = PxScale::from(k * f.height_unscaled());
            let asc = f.ascent_unscaled() * k;
            let desc = f.descent_unscaled() * k;
            let line = st.line * scale;
            let baseline = (line - (asc - desc)) / 2.0 + asc;
            let pad = (st.size * scale * 0.15).ceil() + 2.0;
            let w = (adv + pad * 2.0).ceil().max(1.0) as usize;
            let h = line.ceil().max(1.0) as usize;
            let mut cov = vec![0.0f32; w * h];
            for (id, x) in glyphs {
                let glyph = id.with_scale_and_position(px, point(pad + x, baseline));
                if let Some(o) = f.outline_glyph(glyph) {
                    let b = o.px_bounds();
                    o.draw(|gx, gy, c| {
                        let xx = gx as i32 + b.min.x as i32;
                        let yy = gy as i32 + b.min.y as i32;
                        if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                            let p = &mut cov[yy as usize * w + xx as usize];
                            *p = (*p + c).min(1.0);
                        }
                    });
                }
            }
            let mut rgba = Vec::with_capacity(w * h * 4);
            for c in cov {
                rgba.extend_from_slice(&[255, 255, 255, (c * 255.0 + 0.5) as u8]);
            }
            let tex = g.texture(w as u32, h as u32, &rgba);
            self.cache.insert(
                key.clone(),
                Entry {
                    tex,
                    w: w as f32 / scale,
                    h: h as f32 / scale,
                    pad: pad / scale,
                    used: 0,
                },
            );
        }
        let frame = self.frame;
        let e = self.cache.get_mut(&key).unwrap();
        e.used = frame;
        e
    }

    /// Draws with the line box's top-left at (x, y). Returns the advance width.
    pub fn draw(&mut self, g: &mut Gfx, s: &str, st: Style, x: f32, y: f32, c: Col) -> f32 {
        if s.is_empty() || c[3] <= 0.0 || g.alpha <= 0.0 {
            return self.measure(s, st);
        }
        let adv = self.measure(s, st);
        let e = self.entry(g, s, st);
        let (w, h, pad) = (e.w, e.h, e.pad);
        // Snap to the pixel grid so text stays crisp at rest.
        let sx = ((x - pad) * g.scale).round() / g.scale;
        let sy = (y * g.scale).round() / g.scale;
        g.tex_quad(&e.tex, sx, sy, w, h, c);
        adv
    }

    pub fn draw_center(&mut self, g: &mut Gfx, s: &str, st: Style, cx: f32, y: f32, c: Col) {
        let w = self.measure(s, st);
        self.draw(g, s, st, cx - w / 2.0, y, c);
    }

    #[allow(dead_code)]
    pub fn draw_right(&mut self, g: &mut Gfx, s: &str, st: Style, right: f32, y: f32, c: Col) {
        let w = self.measure(s, st);
        self.draw(g, s, st, right - w, y, c);
    }

    /// Greedy word wrap. The last allowed line ends in an ellipsis if text remains.
    pub fn wrap(&mut self, s: &str, st: Style, max_w: f32, max_lines: usize) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let mut cur = String::new();
        let words: Vec<&str> = s.split_whitespace().collect();
        let mut i = 0;
        while i < words.len() {
            let trial = if cur.is_empty() {
                words[i].to_string()
            } else {
                format!("{} {}", cur, words[i])
            };
            if self.measure(&trial, st) <= max_w || cur.is_empty() {
                cur = trial;
                i += 1;
            } else {
                lines.push(std::mem::take(&mut cur));
                if lines.len() == max_lines {
                    break;
                }
            }
        }
        if !cur.is_empty() && lines.len() < max_lines {
            lines.push(cur);
        } else if i < words.len() {
            if let Some(last) = lines.last_mut() {
                while !last.is_empty() && self.measure(&format!("{}…", last), st) > max_w {
                    let cut = last.rfind(' ').unwrap_or(0);
                    last.truncate(cut);
                }
                last.push('…');
            }
        }
        lines
    }

    /// `s`, cut short with an ellipsis if it is wider than `max_w`.
    pub fn ellipsize(&mut self, s: &str, st: Style, max_w: f32) -> String {
        if self.measure(s, st) <= max_w {
            return s.to_string();
        }
        let mut chars: Vec<char> = s.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            let t: String = chars.iter().collect::<String>() + "…";
            if self.measure(&t, st) <= max_w {
                return t;
            }
        }
        "…".to_string()
    }

    /// Drops strings that haven't been drawn for a while.
    pub fn end_frame(&mut self) {
        self.frame += 1;
        if self.frame % 120 == 0 {
            let f = self.frame;
            self.cache.retain(|_, e| f - e.used < 600);
            if self.widths.len() > 4000 {
                self.widths.clear();
            }
        }
    }
}
