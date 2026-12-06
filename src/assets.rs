//! Textures painted on worker threads and uploaded on the main thread. Anything not ready
//! yet is simply missing: callers draw a white 8% tile and the art fades in over 120 ms.

use crate::art::{self, ArtSpec, ConsoleLook, Icon};
use crate::gfx::Gfx;
use sdl2::render::Texture;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    /// Game art at a pixel size.
    Art((art::Kind, i32, bool, u32), u32, u32),
    Backdrop((art::Kind, i32, bool, u32)),
    /// Console render at a pixel size.
    Console(usize, u32, u32),
    Icon(Icon, u32),
    /// A screenshot file (by path and modified time) at a pixel size.
    Shot(u64, u32, u32),
}

#[derive(Clone)]
enum Job {
    Art(ArtSpec, u32, u32),
    Backdrop(ArtSpec),
    Console(ConsoleLook, Option<PathBuf>, u32, u32),
    Shot(PathBuf, u32, u32),
}

struct Done {
    key: Key,
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

struct Queue {
    jobs: Mutex<Vec<(Key, Job)>>,
    cv: Condvar,
}

pub struct Assets {
    tex: HashMap<Key, (Texture, Instant)>,
    pending: HashSet<Key>,
    queue: Arc<Queue>,
    rx: mpsc::Receiver<Done>,
    pub root: PathBuf,
    frame: u64,
    used: HashMap<Key, u64>,
}

const FADE_MS: f32 = 120.0;

impl Assets {
    pub fn new(root: PathBuf) -> Assets {
        let queue = Arc::new(Queue {
            jobs: Mutex::new(Vec::new()),
            cv: Condvar::new(),
        });
        let (tx, rx) = mpsc::channel();
        let workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .clamp(1, 3);
        for _ in 0..workers {
            let q = queue.clone();
            let tx = tx.clone();
            std::thread::spawn(move || loop {
                let (key, job) = {
                    let mut jobs = q.jobs.lock().unwrap();
                    while jobs.is_empty() {
                        jobs = q.cv.wait(jobs).unwrap();
                    }
                    // Newest first: what is on screen now matters most.
                    jobs.pop().unwrap()
                };
                let (w, h, rgba) = run(job);
                if tx.send(Done { key, w, h, rgba }).is_err() {
                    return;
                }
            });
        }
        Assets {
            tex: HashMap::new(),
            pending: HashSet::new(),
            queue,
            rx,
            root,
            frame: 0,
            used: HashMap::new(),
        }
    }

    fn request(&mut self, key: Key, job: Job) {
        self.used.insert(key, self.frame);
        if self.tex.contains_key(&key) || self.pending.contains(&key) {
            return;
        }
        self.pending.insert(key);
        self.queue.jobs.lock().unwrap().push((key, job));
        self.queue.cv.notify_one();
    }

    /// Uploads finished work. Returns true if anything arrived.
    pub fn poll(&mut self, g: &Gfx) -> bool {
        let mut any = false;
        while let Ok(d) = self.rx.try_recv() {
            self.pending.remove(&d.key);
            let t = g.texture(d.w, d.h, &d.rgba);
            self.tex.insert(d.key, (t, Instant::now()));
            any = true;
        }
        any
    }

    pub fn busy(&self) -> bool {
        !self.pending.is_empty()
    }

    /// True while some texture is still fading in.
    pub fn fading(&self, now: Instant) -> bool {
        self.tex
            .values()
            .any(|(_, t)| (now - *t).as_secs_f32() * 1000.0 < FADE_MS)
    }

    fn get(&self, key: &Key, now: Instant) -> Option<(&Texture, f32)> {
        self.tex
            .get(key)
            .map(|(t, at)| (t, ((now - *at).as_secs_f32() * 1000.0 / FADE_MS).min(1.0)))
    }

    pub fn art(&mut self, a: ArtSpec, w: u32, h: u32, now: Instant) -> Option<(&Texture, f32)> {
        let key = Key::Art(a.key(), w, h);
        self.request(key, Job::Art(a, w, h));
        self.get(&key, now)
    }

    pub fn want_backdrop(&mut self, a: ArtSpec) -> bool {
        let key = Key::Backdrop(a.key());
        self.request(key, Job::Backdrop(a));
        self.tex.contains_key(&key)
    }

    pub fn backdrop_tex(&self, a: ArtSpec) -> Option<&Texture> {
        self.tex.get(&Key::Backdrop(a.key())).map(|t| &t.0)
    }

    /// A console render. `assets/consoles/<id>.png` replaces the drawn stand-in.
    pub fn console(
        &mut self,
        idx: usize,
        id: &str,
        look: ConsoleLook,
        w: u32,
        h: u32,
        now: Instant,
    ) -> Option<(&Texture, f32)> {
        let key = Key::Console(idx, w, h);
        self.used.insert(key, self.frame);
        if !self.tex.contains_key(&key) && !self.pending.contains(&key) {
            let p = self.root.join("consoles").join(format!("{}.png", id));
            let png = if p.exists() { Some(p) } else { None };
            self.request(key, Job::Console(look, png, w, h));
        }
        self.get(&key, now)
    }

    /// A screenshot from disk, scaled to fill w×h. A changed file is loaded again.
    pub fn shot(
        &mut self,
        path: &std::path::Path,
        w: u32,
        h: u32,
        now: Instant,
    ) -> Option<(&Texture, f32)> {
        use std::hash::{Hash, Hasher};
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        path.hash(&mut hs);
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .hash(&mut hs);
        let key = Key::Shot(hs.finish(), w, h);
        self.request(key, Job::Shot(path.to_path_buf(), w, h));
        self.get(&key, now)
    }

    /// Icons are tiny, so they are painted right here.
    pub fn icon(&mut self, g: &Gfx, i: Icon, px: u32) -> &Texture {
        let key = Key::Icon(i, px);
        if !self.tex.contains_key(&key) {
            let img = art::paint_icon(i, px as usize);
            let t = g.texture(px, px, &img.to_rgba8());
            self.tex
                .insert(key, (t, Instant::now() - std::time::Duration::from_secs(1)));
        }
        &self.tex[&key].0
    }

    /// Drops textures the UI hasn't asked for in about 15 s, keeping memory flat while browsing.
    pub fn end_frame(&mut self) {
        self.frame += 1;
        if self.frame % 300 == 0 {
            let (f, used) = (self.frame, &self.used);
            let stale: Vec<Key> = self
                .tex
                .keys()
                .filter(|k| {
                    !matches!(k, Key::Icon(..)) && !used.get(*k).is_some_and(|u| f - u < 900)
                })
                .copied()
                .collect();
            for k in stale {
                if let Some((t, _)) = self.tex.remove(&k) {
                    // Textures aren't freed when dropped; the renderer is still alive here.
                    unsafe { t.destroy() };
                }
            }
            let tex = &self.tex;
            let pending = &self.pending;
            self.used
                .retain(|k, _| tex.contains_key(k) || pending.contains(k));
        }
    }
}

fn run(job: Job) -> (u32, u32, Vec<u8>) {
    match job {
        Job::Art(a, w, h) => {
            if let Some(png) = art::cover_path(a.cover).as_deref().and_then(art::load_png) {
                return boxart(png, w, h);
            }
            (w, h, art::paint(a, w as usize, h as usize).to_rgba8())
        }
        Job::Backdrop(a) => (
            art::BACKDROP_W as u32,
            art::BACKDROP_H as u32,
            art::backdrop(a),
        ),
        Job::Shot(path, w, h) => match art::load_png(&path) {
            Some((pw, ph, px)) => cover(pw, ph, &px, w, h),
            None => (1, 1, vec![0, 0, 0, 0]),
        },
        Job::Console(look, png, w, h) => {
            if let Some((pw, ph, px)) = png.as_deref().and_then(art::load_png) {
                return fit(pw, ph, &px, w, h);
            }
            (
                w,
                h,
                art::paint_console(look, w as usize, h as usize).to_rgba8(),
            )
        }
    }
}

/// Box art in a w×h tile. Art about the tile's shape fills it; any other shape sits whole
/// in the middle, over a dimmed, blurred fill of itself.
fn boxart((sw, sh, px): (u32, u32, Vec<u8>), w: u32, h: u32) -> (u32, u32, Vec<u8>) {
    let ratio = (sw as f32 / sh as f32) / (w as f32 / h as f32);
    if (0.88..=1.14).contains(&ratio) {
        return cover(sw, sh, &px, w, h);
    }
    // The fill: the art cropped to a tiny tile (the box filter blurs it), scaled back up.
    let (tw, th) = ((w / 24).max(2), (h / 24).max(2));
    let (_, _, tiny) = cover(sw, sh, &px, tw, th);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let fy = ((y as f32 + 0.5) / h as f32 * th as f32 - 0.5).clamp(0.0, (th - 1) as f32);
        let (y0, ky) = (fy.floor() as u32, fy.fract());
        let y1 = (y0 + 1).min(th - 1);
        for x in 0..w {
            let fx = ((x as f32 + 0.5) / w as f32 * tw as f32 - 0.5).clamp(0.0, (tw - 1) as f32);
            let (x0, kx) = (fx.floor() as u32, fx.fract());
            let x1 = (x0 + 1).min(tw - 1);
            let at = |xx: u32, yy: u32, c: usize| tiny[((yy * tw + xx) * 4) as usize + c] as f32;
            for c in 0..3 {
                let top = at(x0, y0, c) * (1.0 - kx) + at(x1, y0, c) * kx;
                let bot = at(x0, y1, c) * (1.0 - kx) + at(x1, y1, c) * kx;
                out.push(((top * (1.0 - ky) + bot * ky) * 0.45) as u8);
            }
            out.push(255);
        }
    }
    // The art itself, whole, a little in from the edges.
    let (iw, ih) = ((w as f32 * 0.92) as u32, (h as f32 * 0.92) as u32);
    let (_, _, front) = fit(sw, sh, &px, iw, ih);
    let (ox, oy) = ((w - iw) / 2, (h - ih) / 2);
    for y in 0..ih {
        for x in 0..iw {
            let s = ((y * iw + x) * 4) as usize;
            let a = front[s + 3] as u32;
            if a == 0 {
                continue;
            }
            let d = (((y + oy) * w + x + ox) * 4) as usize;
            for c in 0..3 {
                out[d + c] = ((front[s + c] as u32 * a + out[d + c] as u32 * (255 - a)) / 255) as u8;
            }
        }
    }
    (w, h, out)
}

/// Scales a picture to fill w×h, cropping what overflows, with a box filter.
pub fn cover(sw: u32, sh: u32, src: &[u8], w: u32, h: u32) -> (u32, u32, Vec<u8>) {
    let k = (w as f32 / sw as f32).max(h as f32 / sh as f32);
    let (cx, cy) = (
        (sw as f32 * k - w as f32) / 2.0,
        (sh as f32 * k - h as f32) / 2.0,
    );
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    let span = |d: u32, c: f32, n: u32| {
        let a = (((d as f32 + c) / k) as u32).min(n - 1);
        let b = (((d + 1) as f32 + c) / k) as u32;
        (a, b.clamp(a + 1, n))
    };
    for y in 0..h {
        let (y0, y1) = span(y, cy, sh);
        for x in 0..w {
            let (x0, x1) = span(x, cx, sw);
            let mut acc = [0u32; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = ((sy * sw + sx) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += src[i + c] as u32;
                    }
                }
            }
            let n = (y1 - y0) * (x1 - x0);
            out.extend(acc.iter().map(|v| (v / n) as u8));
        }
    }
    (w, h, out)
}

/// Scales a picture to fit inside w×h (contain), centered, with a box filter.
fn fit(sw: u32, sh: u32, src: &[u8], w: u32, h: u32) -> (u32, u32, Vec<u8>) {
    let k = (w as f32 / sw as f32).min(h as f32 / sh as f32);
    let (dw, dh) = (
        (sw as f32 * k).round().max(1.0) as u32,
        (sh as f32 * k).round().max(1.0) as u32,
    );
    let (ox, oy) = ((w - dw.min(w)) / 2, (h - dh.min(h)) / 2);
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..dh.min(h) {
        for x in 0..dw.min(w) {
            let x0 = (x as f32 / k) as u32;
            let y0 = (y as f32 / k) as u32;
            let x1 = (((x + 1) as f32 / k) as u32).clamp(x0 + 1, sw);
            let y1 = (((y + 1) as f32 / k) as u32).clamp(y0 + 1, sh);
            let mut acc = [0f32; 4];
            let mut n = 0.0;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = ((sy * sw + sx) * 4) as usize;
                    let a = src[i + 3] as f32;
                    acc[0] += src[i] as f32 * a;
                    acc[1] += src[i + 1] as f32 * a;
                    acc[2] += src[i + 2] as f32 * a;
                    acc[3] += a;
                    n += 1.0;
                }
            }
            let o = (((y + oy) * w + x + ox) * 4) as usize;
            if acc[3] > 0.0 {
                out[o] = (acc[0] / acc[3]) as u8;
                out[o + 1] = (acc[1] / acc[3]) as u8;
                out[o + 2] = (acc[2] / acc[3]) as u8;
            }
            out[o + 3] = (acc[3] / n) as u8;
        }
    }
    (w, h, out)
}
