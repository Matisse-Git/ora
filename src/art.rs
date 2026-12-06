//! Pictures painted in code: game art, the blurred backdrop, console renders and icons.
//! A game's box art (see `boxart.rs`), when it has some, takes the painted art's place.

use crate::vector::{icon, Img, Prim, Rgba};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Star,
    Moss,
    Tide,
    Rally,
    Ember,
    Dusk,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ArtSpec {
    pub kind: Kind,
    /// Hue rotation in degrees, for variety across the fake library.
    pub hue: f32,
    pub flip: bool,
    /// The game's box art (`cover_id`), or 0 for the painted art.
    pub cover: u32,
}

impl ArtSpec {
    pub const fn new(kind: Kind) -> ArtSpec {
        ArtSpec {
            kind,
            hue: 0.0,
            flip: false,
            cover: 0,
        }
    }

    /// A stable key for caches.
    pub fn key(&self) -> (Kind, i32, bool, u32) {
        (self.kind, self.hue as i32, self.flip, self.cover)
    }
}

/// Box art files by id (`ArtSpec::cover`, from 1), so `ArtSpec` stays `Copy`.
static COVERS: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// The id of a box art file, the same one each time for the same path.
pub fn cover_id(p: &std::path::Path) -> u32 {
    let mut v = COVERS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = v.iter().position(|q| q == p) {
        return i as u32 + 1;
    }
    v.push(p.to_path_buf());
    v.len() as u32
}

pub fn cover_path(id: u32) -> Option<std::path::PathBuf> {
    let v = COVERS.lock().unwrap_or_else(|e| e.into_inner());
    v.get((id as usize).checked_sub(1)?).cloned()
}

/// The box art, scaled to fill w×h (cropping what overflows), as linear-ish floats.
fn cover_img(a: ArtSpec, w: usize, h: usize) -> Option<Img> {
    let (sw, sh, px) = load_png(&cover_path(a.cover)?)?;
    let (_, _, rgba) = crate::assets::cover(sw, sh, &px, w as u32, h as u32);
    let mut img = Img::new(w, h);
    for (p, c) in img.px.iter_mut().zip(rgba.chunks_exact(4)) {
        *p = [
            c[0] as f32 / 255.0,
            c[1] as f32 / 255.0,
            c[2] as f32 / 255.0,
            1.0,
        ];
    }
    Some(img)
}

/// Paints the art to fill `w`×`h`. Positions follow the CSS gradients of the v4 boards.
pub fn paint(a: ArtSpec, w: usize, h: usize) -> Img {
    let mut img = Img::new(w, h);
    let (fw, fh) = (w as f32, h as f32);
    let c = |x: u32| Rgba::hex(x).hue(a.hue);
    // CSS "farthest-corner" ray length, which percentage stops in radial gradients use.
    let fc = |cx: f32, cy: f32| {
        let dx = cx.max(1.0 - cx) * fw;
        let dy = cy.max(1.0 - cy) * fh;
        (dx * dx + dy * dy).sqrt()
    };
    let disc = |img: &mut Img, cx: f32, cy: f32, r: f32, col: Rgba| {
        img.disc(cx * fw, cy * fh, r * fc(cx, cy), col)
    };
    match a.kind {
        Kind::Star => {
            img.bands(&[(0.58, c(0x06121C)), (0.76, c(0x0B2232)), (1.0, c(0x123142))]);
            for (x, y, r, col) in [
                (0.16, 0.22, 0.008, 0xFFFFFF),
                (0.40, 0.13, 0.008, 0xFFFFFF),
                (0.30, 0.52, 0.008, 0xCFE3EA),
                (0.88, 0.12, 0.008, 0xFFFFFF),
                (0.55, 0.70, 0.006, 0xFFFFFF),
                (0.08, 0.62, 0.006, 0xFFFFFF),
            ] {
                let f = fc(x, y);
                img.radial(x * fw, y * fh, r * f, (r + 0.004) * f, Rgba::hex(col));
            }
            disc(&mut img, 0.70, 0.42, 0.153, c(0xF2C27A));
        }
        Kind::Moss => {
            img.bands(&[
                (0.34, c(0x1E3142)),
                (0.60, c(0x2B4648)),
                (0.74, c(0x1E3B2A)),
                (1.0, c(0x132619)),
            ]);
            img.ellipse(0.88 * fw, 0.62 * fh, 0.52 * fw, 0.36 * fh, c(0x17301F));
            img.ellipse(0.12 * fw, 0.64 * fh, 0.45 * fw, 0.30 * fh, c(0x17301F));
            disc(
                &mut img,
                0.38,
                0.66,
                0.123,
                Rgba(1.0, 190.0 / 255.0, 90.0 / 255.0, 0.32).hue(a.hue),
            );
            disc(&mut img, 0.38, 0.66, 0.03, c(0xFFD27A));
        }
        Kind::Tide => {
            img.bands(&[
                (0.30, c(0x23343F)),
                (0.46, c(0x7E5443)),
                (0.57, c(0xC9744E)),
                (1.0, c(0x0F2C3E)),
            ]);
            disc(&mut img, 0.5, 0.57, 0.183, c(0xFF9E6B));
            img.bands(&[
                (0.57, Rgba::CLEAR),
                (0.70, c(0x1F4E66)),
                (0.84, c(0x163C52)),
                (1.0, c(0x0F2C3E)),
            ]);
        }
        Kind::Rally => {
            img.bands(&[(0.50, c(0xF2A65A)), (0.54, c(0xD9774A)), (1.0, c(0x8C4A2F))]);
            disc(&mut img, 0.78, 0.30, 0.093, c(0xFFE3A3));
            let (ax, ay) = (0.5 * fw, 0.54 * fh);
            let far = (fw + fh) * 2.0;
            let ray = |deg: f32| {
                let r = deg.to_radians();
                (ax + far * r.sin(), ay - far * r.cos())
            };
            img.poly(&[(ax, ay), ray(158.0), ray(202.0)], c(0x3A3438));
            img.poly(&[(ax, ay), ray(179.0), ray(181.0)], c(0xF2D27A));
        }
        Kind::Ember => {
            img.bands(&[(0.62, c(0x2A0F14)), (0.80, c(0x3D1A1A)), (1.0, c(0x24100F))]);
            disc(&mut img, 0.28, 0.30, 0.083, c(0xE8D9B0));
            // A keep on the horizon.
            let base = 0.62 * fh;
            let k = fh / 100.0;
            let x0 = 0.62 * fw;
            img.poly(
                &[
                    (x0, base),
                    (x0, base - 14.0 * k),
                    (x0 + 4.0 * k, base - 14.0 * k),
                    (x0 + 4.0 * k, base - 22.0 * k),
                    (x0 + 8.0 * k, base - 22.0 * k),
                    (x0 + 8.0 * k, base - 14.0 * k),
                    (x0 + 18.0 * k, base - 14.0 * k),
                    (x0 + 18.0 * k, base - 26.0 * k),
                    (x0 + 23.0 * k, base - 26.0 * k),
                    (x0 + 23.0 * k, base),
                ],
                c(0x170709),
            );
        }
        Kind::Dusk => {
            img.vgrad(c(0x06121C), c(0x0B2232));
            for (x, y, r0, r1, col) in [
                (0.62, 0.22, 0.16, 0.34, 0x2B4648),
                (0.74, 0.64, 0.10, 0.28, 0xC9744E),
                (0.28, 0.34, 0.18, 0.36, 0x1F4E66),
            ] {
                let f = fc(x, y);
                img.radial(x * fw, y * fh, r0 * f, r1 * f, c(col));
            }
        }
    }
    if a.flip {
        for y in 0..h {
            img.px[y * w..(y + 1) * w].reverse();
        }
    }
    img
}

pub const BACKDROP_W: usize = 240;
pub const BACKDROP_H: usize = 135;

/// The ambient backdrop: the art over a box 160 px larger than the screen on every side,
/// blurred 90, saturated 150% and dimmed to 55%. Computed at 1/8 scale.
pub fn backdrop(a: ArtSpec) -> Vec<u8> {
    let (bw, bh) = (BACKDROP_W + 40, BACKDROP_H + 40);
    let cover = cover_img(a, bw, bh);
    // Box art is far brighter and busier than the painted art, so it is dimmed further.
    let (s, dim) = if cover.is_some() { (1.0f32, 0.26) } else { (1.5, 0.55) };
    let img = cover.unwrap_or_else(|| paint(a, bw, bh));
    let mut ch: [Vec<f32>; 3] = [vec![0.0; bw * bh], vec![0.0; bw * bh], vec![0.0; bw * bh]];
    for (i, p) in img.px.iter().enumerate() {
        for k in 0..3 {
            ch[k][i] = p[k];
        }
    }
    for c in ch.iter_mut() {
        for _ in 0..3 {
            box_blur(c, bw, bh, 11);
        }
    }
    let m = [
        0.213 + 0.787 * s,
        0.715 - 0.715 * s,
        0.072 - 0.072 * s,
        0.213 - 0.213 * s,
        0.715 + 0.285 * s,
        0.072 - 0.072 * s,
        0.213 - 0.213 * s,
        0.715 - 0.715 * s,
        0.072 + 0.928 * s,
    ];
    let mut out = Vec::with_capacity(BACKDROP_W * BACKDROP_H * 4);
    for y in 20..20 + BACKDROP_H {
        for x in 20..20 + BACKDROP_W {
            let i = y * bw + x;
            let (r, g, b) = (ch[0][i], ch[1][i], ch[2][i]);
            for row in 0..3 {
                let v = (m[row * 3] * r + m[row * 3 + 1] * g + m[row * 3 + 2] * b).clamp(0.0, 1.0)
                    * dim;
                out.push((v * 255.0 + 0.5) as u8);
            }
            out.push(255);
        }
    }
    out
}

fn box_blur(c: &mut [f32], w: usize, h: usize, r: usize) {
    let mut tmp = vec![0.0f32; c.len()];
    let n = (2 * r + 1) as f32;
    for y in 0..h {
        let row = &c[y * w..(y + 1) * w];
        let at = |x: isize| row[x.clamp(0, w as isize - 1) as usize];
        let mut acc: f32 = (-(r as isize)..=r as isize).map(at).sum();
        for x in 0..w {
            tmp[y * w + x] = acc / n;
            acc += at(x as isize + r as isize + 1) - at(x as isize - r as isize);
        }
    }
    for x in 0..w {
        let at = |y: isize| tmp[y.clamp(0, h as isize - 1) as usize * w + x];
        let mut acc: f32 = (-(r as isize)..=r as isize).map(at).sum();
        for y in 0..h {
            c[y * w + x] = acc / n;
            acc += at(y as isize + r as isize + 1) - at(y as isize - r as isize);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    /// A box with a top face, front face and a slot.
    Home { round_lid: bool },
    /// Upright handheld with the screen above the controls.
    Tall,
    /// Landscape handheld with controls either side of the screen.
    Wide,
}

#[derive(Clone, Copy, Debug)]
pub struct ConsoleLook {
    pub form: Form,
    pub top: u32,
    pub front: u32,
    pub accent: u32,
}

/// A stand-in console render in a 600×420 frame, scaled to `w`×`h`.
pub fn paint_console(l: ConsoleLook, w: usize, h: usize) -> Img {
    let mut img = Img::new(w, h);
    let k = (w as f32 / 600.0).min(h as f32 / 420.0);
    let ox = (w as f32 - 600.0 * k) / 2.0;
    let oy = (h as f32 - 420.0 * k) / 2.0;
    let p = |x: f32, y: f32| (ox + x * k, oy + y * k);
    let (top, front, accent) = (Rgba::hex(l.top), Rgba::hex(l.front), Rgba::hex(l.accent));
    let dark = Rgba::hex(0x121214);
    match l.form {
        Form::Home { round_lid } => {
            // Front face.
            let (fx, fy) = p(70.0, 238.0);
            img.rrect(fx, fy, 460.0 * k, 104.0 * k, 16.0 * k, front);
            // Top face, slanted back.
            img.poly(
                &[
                    p(118.0, 120.0),
                    p(482.0, 120.0),
                    p(530.0, 246.0),
                    p(70.0, 246.0),
                ],
                top,
            );
            // Soft light across the top face.
            let (lx, ly) = p(300.0, 150.0);
            img.radial(lx, ly, 0.0, 220.0 * k, Rgba(1.0, 1.0, 1.0, 0.10));
            if round_lid {
                let (cx, cy) = p(230.0, 184.0);
                img.ellipse(cx, cy, 120.0 * k, 46.0 * k, top.scale(0.86));
                img.ellipse(cx, cy - 4.0 * k, 104.0 * k, 38.0 * k, top.scale(1.04));
                let (bx, by) = p(410.0, 196.0);
                img.ellipse(bx, by, 22.0 * k, 9.0 * k, accent);
            } else {
                img.poly(
                    &[
                        p(222.0, 140.0),
                        p(378.0, 140.0),
                        p(386.0, 182.0),
                        p(214.0, 182.0),
                    ],
                    dark,
                );
                img.poly(
                    &[
                        p(214.0, 182.0),
                        p(386.0, 182.0),
                        p(388.0, 190.0),
                        p(212.0, 190.0),
                    ],
                    top.scale(0.8),
                );
                let (bx, by) = p(130.0, 206.0);
                img.rrect(bx, by, 52.0 * k, 16.0 * k, 8.0 * k, accent);
                let (bx, by) = p(418.0, 206.0);
                img.rrect(bx, by, 52.0 * k, 16.0 * k, 8.0 * k, top.scale(0.72));
            }
            // Ports along the front.
            for x in [120.0, 186.0] {
                let (px, py) = p(x, 278.0);
                img.rrect(px, py, 44.0 * k, 26.0 * k, 6.0 * k, dark);
            }
            let (lx, ly) = p(470.0, 284.0);
            img.disc(lx, ly, 6.0 * k, accent);
        }
        Form::Tall => {
            let (bx, by) = p(200.0, 30.0);
            img.rrect(bx, by, 200.0 * k, 360.0 * k, 22.0 * k, top);
            let (bx, by) = p(330.0, 300.0);
            img.rrect(bx, by, 70.0 * k, 90.0 * k, 44.0 * k, top);
            let (sx, sy) = p(222.0, 56.0);
            img.rrect(sx, sy, 156.0 * k, 132.0 * k, 12.0 * k, Rgba::hex(0x4A4A58));
            let (sx, sy) = p(246.0, 74.0);
            img.rrect(sx, sy, 108.0 * k, 96.0 * k, 4.0 * k, Rgba::hex(0x9DB07A));
            let (dx, dy) = p(250.0, 268.0);
            img.rrect(
                dx - 26.0 * k,
                dy - 8.0 * k,
                52.0 * k,
                16.0 * k,
                3.0 * k,
                dark,
            );
            img.rrect(
                dx - 8.0 * k,
                dy - 26.0 * k,
                16.0 * k,
                52.0 * k,
                3.0 * k,
                dark,
            );
            let (ax, ay) = p(366.0, 252.0);
            img.disc(ax, ay, 13.0 * k, accent);
            let (bx2, by2) = p(334.0, 272.0);
            img.disc(bx2, by2, 13.0 * k, accent);
        }
        Form::Wide => {
            let (bx, by) = p(70.0, 120.0);
            img.rrect(bx, by, 460.0 * k, 200.0 * k, 92.0 * k, top);
            let (lx, ly) = p(300.0, 150.0);
            img.radial(lx, ly, 0.0, 200.0 * k, Rgba(1.0, 1.0, 1.0, 0.08));
            let (sx, sy) = p(196.0, 144.0);
            img.rrect(sx, sy, 208.0 * k, 152.0 * k, 14.0 * k, Rgba::hex(0x24242C));
            let (sx, sy) = p(212.0, 160.0);
            img.rrect(sx, sy, 176.0 * k, 120.0 * k, 4.0 * k, Rgba::hex(0x3C5A78));
            let (dx, dy) = p(134.0, 220.0);
            img.rrect(
                dx - 24.0 * k,
                dy - 8.0 * k,
                48.0 * k,
                16.0 * k,
                3.0 * k,
                dark,
            );
            img.rrect(
                dx - 8.0 * k,
                dy - 24.0 * k,
                16.0 * k,
                48.0 * k,
                3.0 * k,
                dark,
            );
            let (ax, ay) = p(478.0, 206.0);
            img.disc(ax, ay, 13.0 * k, accent);
            let (bx2, by2) = p(450.0, 232.0);
            img.disc(bx2, by2, 13.0 * k, accent);
            let _ = front;
        }
    }
    img
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Settings,
    Power,
    Wifi,
    WifiOff,
    Star,
    StarLine,
    Grid,
    Play,
    More,
    Save,
    Load,
    Volume,
    Sun,
    Screen,
    Quit,
    Check,
    Chevron,
    Lock,
    Eye,
    Shift,
    Delete,
    Cartridge,
    LeftRight,
    Folder,
    FolderAdd,
    Move,
    Copy,
    Usb,
    Game,
    Picture,
    Film,
    Doc,
    Chip,
    Info,
    Trash,
    Pencil,
    Eject,
}

/// White icon at `px` pixels square.
pub fn paint_icon(i: Icon, px: usize) -> Img {
    use Prim::*;
    let star = vec![
        (16.0, 4.5),
        (19.4, 11.5),
        (27.0, 12.6),
        (21.5, 18.0),
        (22.8, 25.6),
        (16.0, 22.0),
        (9.2, 25.6),
        (10.5, 18.0),
        (5.0, 12.6),
        (12.6, 11.5),
    ];
    let wifi = |faded: f32| {
        let _ = faded;
        vec![
            Arc(16.0, 24.33, 16.5, -134.2, 88.4),
            Arc(16.0, 24.34, 10.0, -134.4, 88.8),
            Arc(16.0, 24.57, 3.8, -133.2, 86.4),
            Disc(16.0, 25.6, 1.4),
        ]
    };
    let (prims, stroke) = match i {
        Icon::Settings => (
            vec![
                Seg(5.0, 10.0, 16.0, 10.0),
                Seg(24.0, 10.0, 27.0, 10.0),
                Seg(5.0, 22.0, 8.0, 22.0),
                Seg(16.0, 22.0, 27.0, 22.0),
                Ring(20.0, 10.0, 3.5),
                Ring(12.0, 22.0, 3.5),
            ],
            2.5,
        ),
        Icon::Power => (
            vec![
                Seg(16.0, 5.0, 16.0, 15.0),
                Arc(16.0, 16.48, 10.0, -50.2, 280.4),
            ],
            2.5,
        ),
        Icon::Wifi => (wifi(1.0), 2.5),
        Icon::WifiOff => {
            let mut v = wifi(0.45);
            v.push(Seg(6.0, 6.0, 26.0, 26.0));
            (v, 2.5)
        }
        Icon::Star => (vec![Poly(star.clone()), PolyLine(star)], 2.0),
        Icon::StarLine => (vec![PolyLine(star)], 2.2),
        Icon::Grid => (
            vec![
                RRect(5.0, 5.0, 9.0, 9.0, 2.5),
                RRect(18.0, 5.0, 9.0, 9.0, 2.5),
                RRect(5.0, 18.0, 9.0, 9.0, 2.5),
                RRect(18.0, 18.0, 9.0, 9.0, 2.5),
            ],
            2.5,
        ),
        Icon::Play => (
            vec![
                Poly(vec![(9.0, 5.5), (26.0, 16.0), (9.0, 26.5)]),
                PolyLine(vec![(9.0, 5.5), (26.0, 16.0), (9.0, 26.5)]),
            ],
            2.5,
        ),
        Icon::More => (
            vec![
                Disc(5.5, 16.0, 3.0),
                Disc(16.0, 16.0, 3.0),
                Disc(26.5, 16.0, 3.0),
            ],
            0.0,
        ),
        Icon::Save | Icon::Load => {
            let mut v = if i == Icon::Save {
                vec![
                    Seg(16.0, 4.0, 16.0, 18.0),
                    Seg(10.0, 12.0, 16.0, 18.0),
                    Seg(22.0, 12.0, 16.0, 18.0),
                ]
            } else {
                vec![
                    Seg(16.0, 18.0, 16.0, 4.0),
                    Seg(10.0, 10.0, 16.0, 4.0),
                    Seg(22.0, 10.0, 16.0, 4.0),
                ]
            };
            v.extend([
                Seg(5.0, 20.0, 5.0, 25.0),
                Arc(8.0, 25.0, 3.0, 90.0, 90.0),
                Seg(8.0, 28.0, 24.0, 28.0),
                Arc(24.0, 25.0, 3.0, 0.0, 90.0),
                Seg(27.0, 25.0, 27.0, 20.0),
            ]);
            (v, 2.5)
        }
        Icon::Volume => {
            let cone = vec![
                (5.0, 12.0),
                (10.0, 12.0),
                (17.0, 6.0),
                (17.0, 26.0),
                (10.0, 20.0),
                (5.0, 20.0),
            ];
            (
                vec![
                    Poly(cone.clone()),
                    PolyLine(cone),
                    Arc(18.03, 16.0, 6.0, -48.6, 97.2),
                ],
                2.5,
            )
        }
        Icon::Sun => (
            vec![
                Disc(16.0, 16.0, 5.5),
                Seg(16.0, 3.0, 16.0, 6.0),
                Seg(16.0, 26.0, 16.0, 29.0),
                Seg(3.0, 16.0, 6.0, 16.0),
                Seg(26.0, 16.0, 29.0, 16.0),
                Seg(6.8, 6.8, 8.9, 8.9),
                Seg(23.1, 23.1, 25.2, 25.2),
                Seg(6.8, 25.2, 8.9, 23.1),
                Seg(23.1, 8.9, 25.2, 6.8),
            ],
            2.5,
        ),
        Icon::Screen => (
            vec![
                RRect(4.0, 7.0, 24.0, 18.0, 3.0),
                Seg(9.0, 12.0, 9.0, 11.0),
                Seg(9.0, 11.0, 11.0, 11.0),
                Seg(23.0, 12.0, 23.0, 11.0),
                Seg(23.0, 11.0, 21.0, 11.0),
                Seg(9.0, 20.0, 9.0, 21.0),
                Seg(9.0, 21.0, 11.0, 21.0),
                Seg(23.0, 20.0, 23.0, 21.0),
                Seg(23.0, 21.0, 21.0, 21.0),
            ],
            2.5,
        ),
        Icon::Quit => (
            vec![
                Seg(13.0, 5.0, 8.0, 5.0),
                Arc(8.0, 8.0, 3.0, 180.0, 90.0),
                Seg(5.0, 8.0, 5.0, 24.0),
                Arc(8.0, 24.0, 3.0, 90.0, 90.0),
                Seg(8.0, 27.0, 13.0, 27.0),
                Seg(20.0, 10.0, 26.0, 16.0),
                Seg(26.0, 16.0, 20.0, 22.0),
                Seg(26.0, 16.0, 12.0, 16.0),
            ],
            2.5,
        ),
        Icon::Check => (
            vec![
                Seg(6.67, 16.67, 12.67, 22.67),
                Seg(12.67, 22.67, 25.33, 10.0),
            ],
            4.0,
        ),
        Icon::Chevron => (
            vec![Seg(12.0, 8.0, 20.0, 16.0), Seg(20.0, 16.0, 12.0, 24.0)],
            2.5,
        ),
        Icon::Lock => (
            vec![
                RRect(8.0, 14.0, 16.0, 13.0, 3.0),
                Arc(16.0, 11.0, 5.0, 180.0, 180.0),
                Seg(11.0, 11.0, 11.0, 14.0),
                Seg(21.0, 11.0, 21.0, 14.0),
            ],
            2.5,
        ),
        Icon::Eye => (
            vec![
                Arc(16.0, 22.56, 14.56, -153.2, 126.4),
                Arc(16.0, 9.44, 14.56, 26.8, 126.4),
                Ring(16.0, 16.0, 4.0),
            ],
            2.5,
        ),
        Icon::Shift => (
            vec![PolyLine(vec![
                (16.0, 5.0),
                (27.0, 16.0),
                (21.0, 16.0),
                (21.0, 26.0),
                (11.0, 26.0),
                (11.0, 16.0),
                (5.0, 16.0),
            ])],
            2.5,
        ),
        Icon::Delete => (
            vec![
                PolyLine(vec![(11.0, 8.0), (28.0, 8.0), (28.0, 24.0), (11.0, 24.0), (4.0, 16.0)]),
                Seg(16.0, 12.0, 23.0, 20.0),
                Seg(23.0, 12.0, 16.0, 20.0),
            ],
            2.5,
        ),
        Icon::Cartridge => (
            vec![
                PolyLine(vec![
                    (10.0, 4.0),
                    (19.5, 4.0),
                    (25.0, 9.5),
                    (25.0, 26.0),
                    (23.0, 28.0),
                    (9.0, 28.0),
                    (7.0, 26.0),
                    (7.0, 7.0),
                ]),
                Seg(12.0, 8.5, 12.0, 12.0),
                Seg(15.5, 8.5, 15.5, 12.0),
                Seg(19.0, 8.5, 19.0, 12.0),
            ],
            1.5,
        ),
        Icon::LeftRight => (
            vec![
                Poly(vec![(1.0, 16.0), (11.0, 8.0), (11.0, 24.0)]),
                Poly(vec![(31.0, 16.0), (21.0, 8.0), (21.0, 24.0)]),
            ],
            0.0,
        ),
        Icon::Folder | Icon::FolderAdd | Icon::Move => {
            let mut v = vec![PolyLine(vec![
                (4.0, 9.0),
                (13.0, 9.0),
                (16.0, 12.0),
                (28.0, 12.0),
                (28.0, 26.0),
                (4.0, 26.0),
            ])];
            match i {
                Icon::FolderAdd => {
                    v.push(Seg(16.0, 15.5, 16.0, 22.5));
                    v.push(Seg(12.5, 19.0, 19.5, 19.0));
                }
                Icon::Move => {
                    v.push(Seg(11.0, 19.0, 21.0, 19.0));
                    v.push(Seg(17.5, 15.5, 21.0, 19.0));
                    v.push(Seg(21.0, 19.0, 17.5, 22.5));
                }
                _ => {}
            }
            (v, 2.5)
        }
        Icon::Copy => (
            vec![
                RRect(11.0, 11.0, 16.0, 16.0, 3.0),
                Seg(22.0, 5.5, 8.5, 5.5),
                Seg(5.5, 8.5, 5.5, 22.0),
                Arc(8.5, 8.5, 3.0, 180.0, 90.0),
            ],
            2.5,
        ),
        Icon::Usb => (
            vec![
                RRect(9.0, 13.0, 14.0, 15.0, 3.0),
                RRect(12.0, 4.0, 8.0, 9.0, 1.0),
                Seg(14.5, 7.5, 14.5, 9.0),
                Seg(17.5, 7.5, 17.5, 9.0),
            ],
            2.5,
        ),
        Icon::Game => (
            vec![
                RRect(7.0, 5.0, 18.0, 22.0, 2.5),
                RRect(11.0, 9.0, 10.0, 7.0, 1.0),
            ],
            2.5,
        ),
        Icon::Picture => (
            vec![
                RRect(5.0, 7.0, 22.0, 18.0, 3.0),
                Disc(12.0, 13.0, 2.2),
                Seg(5.5, 22.5, 13.0, 16.0),
                Seg(13.0, 16.0, 18.0, 20.5),
                Seg(16.0, 18.5, 20.5, 15.0),
                Seg(20.5, 15.0, 26.5, 20.5),
            ],
            2.5,
        ),
        Icon::Film => (
            vec![
                RRect(5.0, 7.0, 22.0, 18.0, 3.0),
                Poly(vec![(13.5, 11.5), (20.5, 16.0), (13.5, 20.5)]),
            ],
            2.5,
        ),
        Icon::Doc => (
            vec![
                PolyLine(vec![(8.0, 4.0), (19.0, 4.0), (25.0, 10.0), (25.0, 28.0), (8.0, 28.0)]),
                Seg(12.5, 15.0, 20.5, 15.0),
                Seg(12.5, 19.5, 20.5, 19.5),
                Seg(12.5, 24.0, 17.5, 24.0),
            ],
            2.5,
        ),
        Icon::Chip => {
            let mut v = vec![RRect(9.0, 9.0, 14.0, 14.0, 2.0)];
            for x in [12.5, 16.0, 19.5] {
                v.push(Seg(x, 4.5, x, 9.0));
                v.push(Seg(x, 23.0, x, 27.5));
                v.push(Seg(4.5, x, 9.0, x));
                v.push(Seg(23.0, x, 27.5, x));
            }
            (v, 2.0)
        }
        Icon::Info => (
            vec![
                Ring(16.0, 16.0, 12.0),
                Seg(16.0, 14.5, 16.0, 22.0),
                Disc(16.0, 10.0, 1.7),
            ],
            2.5,
        ),
        Icon::Trash => (
            vec![
                Seg(5.0, 8.0, 27.0, 8.0),
                Seg(12.0, 8.0, 12.0, 5.0),
                Seg(12.0, 5.0, 20.0, 5.0),
                Seg(20.0, 5.0, 20.0, 8.0),
                Seg(8.0, 8.0, 9.5, 27.0),
                Seg(9.5, 27.0, 22.5, 27.0),
                Seg(22.5, 27.0, 24.0, 8.0),
            ],
            2.5,
        ),
        Icon::Pencil => (
            vec![
                PolyLine(vec![(21.0, 5.0), (27.0, 11.0), (12.0, 26.0), (6.0, 26.0), (6.0, 20.0)]),
                Seg(17.5, 8.5, 23.5, 14.5),
            ],
            2.5,
        ),
        Icon::Eject => (
            vec![
                Poly(vec![(16.0, 6.0), (26.0, 18.0), (6.0, 18.0)]),
                Seg(6.0, 25.0, 26.0, 25.0),
            ],
            2.5,
        ),
    };
    icon(&prims, 32.0, stroke, px, px)
}

/// Loads a PNG as RGBA bytes, if the file exists and decodes.
pub fn load_png(path: &std::path::Path) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::open(path).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some((w, h, img.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn art_is_opaque_and_colored() {
        for k in [
            Kind::Star,
            Kind::Moss,
            Kind::Tide,
            Kind::Rally,
            Kind::Ember,
            Kind::Dusk,
        ] {
            let img = paint(ArtSpec::new(k), 64, 48);
            let p = img.px[10 * 64 + 10];
            assert!(p[3] > 0.99, "{:?} alpha {:?}", k, p);
            assert!(p[0] + p[1] + p[2] > 0.01, "{:?} color {:?}", k, p);
            let b = backdrop(ArtSpec::new(k));
            let mid = (67 * BACKDROP_W + 120) * 4;
            assert!(
                b[mid] as u32 + b[mid + 1] as u32 + b[mid + 2] as u32 > 3,
                "{:?} backdrop {:?}",
                k,
                &b[mid..mid + 4]
            );
        }
    }
}
