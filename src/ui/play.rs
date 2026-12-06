//! A game, and the quick menu over it.
//!
//! A game with a file runs in a libretro core (`crate::retro`). The made-up library's games
//! have no file and run as a stand-in: their art, full screen.

use super::cards::{Id, AMBER, CORAL};
use super::LR;
use super::{App, From, Screen};
use crate::anim::{Fade, RectSpring, Spring, BOUNCE, GLIDE};
use crate::art::{ArtSpec, Icon};
use crate::gfx::{black, hex, white, RR, W};
use crate::input::{Button, Press};
use crate::model::{self, Save, SLOTS};
use crate::power;
use crate::retro::{self, Core, Dirs, Pixels};
use crate::text::{self, Style};
use sdl2::audio::{AudioQueue, AudioSpecDesired};
use sdl2::pixels::PixelFormatEnum;
use sdl2::render::{BlendMode, Texture};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const QX: f32 = 1072.0;
const QY: f32 = 212.0;
const COL_W: f32 = 170.0;
const QGAP: f32 = 24.0;
/// Six rows and their gaps total 696, the height of the 4:3 picture beside them.
const ROW_H: [f32; 6] = [100.0, 144.0, 80.0, 80.0, 96.0, 96.0];
const ROW_GAP: f32 = 20.0;
/// Each tile's row and column span.
const SPANS: [(usize, usize, usize); 9] = [
    (0, 0, 4),
    (1, 0, 2),
    (1, 2, 4),
    (2, 0, 4),
    (3, 0, 4),
    (4, 0, 2),
    (4, 2, 4),
    (5, 0, 2),
    (5, 2, 4),
];
const RESUME: usize = 0;
const SAVE: usize = 1;
const LOAD: usize = 2;
const VOLUME: usize = 3;
const BRIGHTNESS: usize = 4;
const SCREEN: usize = 5;
const PERFORMANCE: usize = 6;
const SETTINGS: usize = 7;
const QUIT: usize = 8;
const MODES: [&str; 3] = ["Pixel perfect", "Fit", "Fill"];
/// How each screen mode is saved in `ora.conf` (`screen_mode`).
const MODE_KEYS: [&str; 3] = ["pixel_perfect", "fit", "fill"];

/// The saved screen mode; Fit when there is none.
pub(super) fn screen_mode(saved: Option<&str>) -> usize {
    MODE_KEYS.iter().position(|&k| Some(k) == saved).unwrap_or(1)
}
/// The quick menu shows the game inside this, left of the tiles.
const MENU_W: f32 = 928.0;
const MENU_H: f32 = 696.0;

const SHOT: (f32, f32) = (408.0, 306.0);
const SLOT_X: f32 = 96.0;
const SLOT_Y: f32 = 176.0;
const SLOT_GAP: f32 = 32.0;
const SLOT_PITCH_Y: f32 = 306.0 + 14.0 + 36.0 + 40.0;

const BIG: Style = Style {
    size: 34.0,
    line: 40.0,
    weight: 700,
    track: 0.0,
};
const RESUME_ST: Style = Style {
    size: 36.0,
    line: 44.0,
    weight: 800,
    track: 0.0,
};
const SMALL: Style = Style {
    size: 28.0,
    line: 36.0,
    weight: 700,
    track: 0.0,
};
const HEAVY: Style = Style {
    size: 30.0,
    line: 40.0,
    weight: 800,
    track: 0.0,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Slot {
    /// The automatic Resume point, first in Load.
    Resume,
    Used(usize),
    Empty(usize),
}

struct Slots {
    load: bool,
    list: Vec<Slot>,
    focus: usize,
    /// First A on a used slot: "Press A again" until this drains (2 s).
    confirm: Option<Instant>,
    /// Just saved into this slot; back to the menu shortly.
    saved: Option<(usize, Instant)>,
    pop: Spring,
}

pub struct PlayState {
    pub game: Option<usize>,
    back: Screen,
    started: Instant,
    frame: RectSpring,
    loaded: bool,
    loaded_at: Option<Instant>,
    /// The first frame cross-fading in over the dimmed launch frame.
    first: Fade,
    /// How much of the blurred backdrop shows behind the game.
    pub blur: Fade,
    /// The quick menu's frame border and shadow.
    menu: Fade,
    mode: usize,
    focus: usize,
    col: usize,
    grid: Fade,
    grid_at: Option<Instant>,
    slots: Option<Slots>,
    slots_vis: Fade,
    /// The frame flying into Home's first card after Quit.
    fly: Option<(ArtSpec, RectSpring)>,
    /// The save to load once the core starts: `resume`, `state1`…, or none.
    state: Option<String>,
    /// The emulator, once it has started.
    run: Option<Run>,
    /// The picture's display aspect and height in the core's pixels, for sizing the frame.
    aspect: f32,
    src_h: u32,
}

/// A game running in a core.
struct Run {
    core: Core,
    queue: Option<AudioQueue<i16>>,
    /// The core's picture, at its own size.
    raw: Option<(Texture, u32, u32, Pixels)>,
    /// The picture scaled up by a whole number, then smoothly to the screen ("sharp bilinear").
    sharp: Option<(Texture, u32, u32)>,
    sharp_stale: bool,
    sound: Vec<i16>,
    /// Frames owed to the core, from elapsed time.
    acc: f64,
    last: Instant,
    /// Seconds played.
    played: f64,
}

impl Run {
    /// Frees the textures. Not in Drop: the renderer may be gone by then.
    fn free(&mut self) {
        for t in [self.raw.take().map(|r| r.0), self.sharp.take().map(|r| r.0)]
            .into_iter()
            .flatten()
        {
            unsafe { t.destroy() };
        }
    }

    /// The texture to draw for screen mode `mode`.
    fn texture(&self, mode: usize) -> Option<&Texture> {
        match (&self.sharp, &self.raw) {
            (Some((t, ..)), _) if mode != 0 && !self.sharp_stale => Some(t),
            (_, Some((t, ..))) => Some(t),
            _ => None,
        }
    }
}

/// The emulator's name as its makers write it, for the game sheet.
pub(super) fn core_title(console: &str) -> &'static str {
    crate::model::spec(console).map_or("None", |c| c.core.1)
}

fn set_scale(t: &Texture, smooth: bool) {
    use sdl2::sys::SDL_ScaleMode::*;
    let m = if smooth {
        SDL_ScaleModeLinear
    } else {
        SDL_ScaleModeNearest
    };
    unsafe { sdl2::sys::SDL_SetTextureScaleMode(t.raw(), m) };
}

impl PlayState {
    /// `mode`: the screen mode, from `screen_mode`.
    pub fn new(mode: usize) -> PlayState {
        let now = Instant::now();
        PlayState {
            game: None,
            back: Screen::Home,
            started: now,
            frame: RectSpring::new(GLIDE),
            loaded: false,
            loaded_at: None,
            first: Fade::new(0.0, 120.0, 120.0),
            blur: Fade::new(1.0, 180.0, 180.0),
            menu: Fade::new(0.0, 180.0, 180.0),
            mode,
            focus: 0,
            col: 0,
            grid: Fade::new(0.0, 180.0, 120.0),
            grid_at: None,
            slots: None,
            slots_vis: Fade::new(0.0, 180.0, 120.0),
            fly: None,
            state: None,
            run: None,
            aspect: 4.0 / 3.0,
            src_h: 240,
        }
    }

    /// Where the game sits on screen in screen mode `mode`.
    fn game_rect_in(&self, mode: usize) -> RR {
        let a = self.aspect;
        let fit = |h: f32| {
            let w = (h * a).min(W).round();
            let h = (w / a).round();
            RR::new(
                ((W - w) / 2.0).round(),
                ((1080.0 - h) / 2.0).round(),
                w,
                h,
                0.0,
            )
        };
        match mode {
            // The biggest whole-number scale that fits.
            0 => {
                let h = self.src_h.max(1) as f32;
                let k = (1080.0 / h).min(W / (h * a)).floor().max(1.0);
                fit(h * k)
            }
            1 => fit(1080.0),
            _ => RR::new(0.0, 0.0, W, 1080.0, 0.0),
        }
    }

    fn game_rect(&self) -> RR {
        self.game_rect_in(self.mode)
    }

    /// The game shrinks by the same amount in every mode, so modes keep their sizes.
    fn menu_scale(&self) -> f32 {
        let fit = self.game_rect_in(1);
        (MENU_W / fit.w)
            .min(MENU_H / fit.h)
            .min(MENU_W / self.game_rect().w)
    }

    /// The area beside the quick menu's tiles that holds the game.
    fn menu_box(&self) -> RR {
        let k = self.menu_scale();
        let b = if self.mode == 2 {
            self.game_rect()
        } else {
            self.game_rect_in(1)
        };
        let (w, h) = (b.w * k, b.h * k);
        RR::new(96.0 + (MENU_W - w) / 2.0, 212.0, w, h, 24.0)
    }

    fn menu_rect(&self) -> RR {
        let bx = self.menu_box();
        if self.mode != 0 {
            return bx;
        }
        let g = self.game_rect();
        let k = self.menu_scale();
        let (w, h) = (g.w * k, g.h * k);
        RR::new(bx.cx() - w / 2.0, bx.cy() - h / 2.0, w, h, 8.0)
    }

    pub fn running(&self) -> bool {
        self.game.is_some()
    }

    /// Home opens the menu once the game has drawn, and not in the first 250 ms.
    pub fn can_menu(&self, now: Instant) -> bool {
        self.loaded_at
            .is_some_and(|t| now - t >= Duration::from_millis(250))
    }
}

fn tile(i: usize, rise: f32) -> RR {
    let (row, c0, c1) = SPANS[i];
    let n = (c1 - c0) as f32;
    let y = QY + ROW_H[..row].iter().sum::<f32>() + row as f32 * ROW_GAP + rise;
    RR::new(
        QX + c0 as f32 * (COL_W + QGAP),
        y,
        n * COL_W + (n - 1.0) * QGAP,
        ROW_H[row],
        28.0,
    )
}

fn slot_rect(i: usize, rise: f32) -> RR {
    let (c, r) = (i % 4, i / 4);
    RR::new(
        SLOT_X + c as f32 * (SHOT.0 + SLOT_GAP),
        SLOT_Y + r as f32 * SLOT_PITCH_Y + rise,
        SHOT.0,
        SHOT.1,
        24.0,
    )
}

fn minutes_now() -> i64 {
    chrono::Local::now().timestamp() / 60
}

impl App {
    /// Starts game `g`: its picture grows from `src` to full screen and waits on the core.
    /// `state` is the save to start from: `resume` (the Resume point), `state1`… or none.
    pub(super) fn play_launch(&mut self, g: usize, src: RR, back: Screen, state: Option<&str>) {
        self.run_end();
        let p = &mut self.play;
        p.game = Some(g);
        p.back = back;
        p.started = self.now;
        p.state = state.map(str::to_string);
        p.aspect = 4.0 / 3.0;
        p.src_h = 240;
        p.frame.jump(src);
        p.frame.set(p.game_rect());
        p.loaded = false;
        p.loaded_at = None;
        p.first = Fade::new(0.0, 120.0, 120.0);
        p.blur = Fade::new(1.0, 180.0, 180.0);
        p.menu = Fade::new(0.0, 180.0, 180.0);
        p.grid = Fade::new(0.0, 180.0, 120.0);
        p.slots = None;
        p.slots_vis = Fade::new(0.0, 180.0, 120.0);
        p.focus = RESUME;
        self.bd_want = Some(self.m.games[g].art);
        self.go(Screen::Game);
    }

    pub(super) fn game_press(&mut self, p: Press) {
        // B cancels while it loads.
        if !self.play.loaded && p.b == Button::B && !p.repeat {
            self.play_cancel();
        }
    }

    /// Back to where the game was started from, without it.
    fn play_cancel(&mut self) {
        self.run_end();
        self.play.game = None;
        let back = self.play.back;
        self.go(back);
        if back == Screen::Home {
            self.home_enter(false);
        }
    }

    /// Before sleeping, turning off or restarting: the running game's Resume point, play
    /// time and battery save are written, and it stops.
    pub(super) fn play_stop(&mut self) {
        let Some(g) = self.play.game else {
            return;
        };
        if let Some(r) = &self.play.run {
            let played = (r.played / 60.0).ceil() as u32;
            self.state_write(g, "resume");
            self.m.games[g].minutes += played;
        }
        self.run_end();
        self.play.game = None;
        self.m.save_data();
    }

    /// Stops the core, which writes the battery save.
    fn run_end(&mut self) {
        if let Some(mut r) = self.play.run.take() {
            r.free();
        }
    }

    /// The core for game `g`, if it is installed.
    fn core_path(&self, g: usize) -> Result<PathBuf, String> {
        let con = &self.m.consoles[self.m.games[g].console];
        if let Some(f) = &self.emu.force {
            return Ok(f.clone());
        }
        let ext = if cfg!(windows) { "dll" } else { "so" };
        crate::model::spec(con.id)
            .map(|c| c.core.0)
            .zip(self.emu.cores.as_ref())
            .map(|(n, dir)| dir.join(format!("{n}_libretro.{ext}")))
            .filter(|p| p.exists())
            .ok_or_else(|| format!("There's no emulator for {} yet", con.name))
    }

    /// The game's sound, at its rate, to wherever sound goes now (see `sound_follow`).
    pub(super) fn open_sound(&self, rate: f64) -> Option<AudioQueue<i16>> {
        self.audio.as_ref().and_then(|a| {
            let want = AudioSpecDesired {
                freq: Some(rate.round() as i32),
                channels: Some(2),
                samples: Some(512),
            };
            a.open_queue::<i16, _>(None, &want)
                .map_err(|e| eprintln!("ora: no sound: {e}"))
                .ok()
        })
    }

    /// Opens the running game's sound again, where sound goes now; it plays on only if
    /// the game is on screen.
    pub(super) fn sound_reopen(&mut self) {
        let playing = self.screen == Screen::Game && !self.ov_open;
        let Some(rate) = self.play.run.as_ref().map(|r| r.core.sample_rate) else {
            return;
        };
        let q = self.open_sound(rate);
        if let (Some(q), true) = (&q, playing) {
            q.resume();
        }
        if let Some(r) = self.play.run.as_mut() {
            r.queue = q;
        }
    }

    /// Starts the core for the launched game.
    fn core_start(&mut self, g: usize) {
        let started = self.core_path(g).and_then(|lib| {
            let game = &self.m.games[g];
            let rom = game.path.clone().ok_or("no file")?;
            let saves = self
                .m
                .saves_dir
                .as_ref()
                .map(|d| d.join(self.m.consoles[game.console].id))
                .unwrap_or_else(|| self.emu.system.clone());
            let _ = std::fs::create_dir_all(&saves);
            let dirs = Dirs {
                system: self.emu.system.clone(),
                saves,
            };
            Core::load(&lib, &rom, self.m.save_file(g, "srm"), &dirs)
        });
        let mut core = match started {
            Ok(c) => c,
            Err(e) => {
                eprintln!("ora: {e}");
                self.play_cancel();
                self.toast(&e);
                return;
            }
        };
        if let Some(ext) = self.play.state.clone() {
            let state = self.m.save_file(g, &ext).and_then(|p| std::fs::read(p).ok());
            if let Some(data) = state {
                if !core.load_state(&data) {
                    eprintln!("ora: {} couldn't load {ext}", core.name);
                } else if let Some(n) = ext.strip_prefix("state") {
                    self.toast(&format!("Loaded slot {n}"));
                }
            }
        }
        let queue = self.open_sound(core.sample_rate);
        if let Some(q) = &queue {
            q.resume();
        }
        self.play.run = Some(Run {
            core,
            queue,
            raw: None,
            sharp: None,
            sharp_stale: false,
            sound: Vec::new(),
            acc: 0.0,
            last: self.now,
            played: 0.0,
        });
    }

    /// Runs the core for the time since the last call and uploads its picture.
    fn core_run(&mut self) {
        let level = self.settings.level(Id::Volume) as i32;
        let vol = level * level; // out of 10 000: loudness feels about squared
        let pad = self.pad;
        let now = self.now;
        let tc = &self.g.tc;
        let Some(r) = self.play.run.as_mut() else {
            return;
        };
        let dt = (now - r.last).as_secs_f64().min(0.1);
        r.last = now;
        r.played += dt;
        // Time decides how many frames to run; the sound queue nudges the speed by up to 2%
        // to keep about three frames of sound waiting, so it neither runs dry nor lags.
        let per_frame = r.core.sample_rate / r.core.fps;
        let mut speed = 1.0;
        if let Some(q) = &r.queue {
            let waiting = q.size() as f64 / 4.0 / per_frame;
            speed += ((3.0 - waiting) * 0.005).clamp(-0.02, 0.02);
            if waiting < 0.5 {
                r.acc = r.acc.max(1.0);
            } else if waiting > 10.0 {
                q.clear();
            }
        }
        r.acc += dt * r.core.fps * speed;
        let n = r.acc.floor().clamp(0.0, 3.0);
        r.acc = (r.acc - n).min(0.99);
        for _ in 0..n as usize {
            r.core.run(pad);
            r.core.take_audio(&mut r.sound);
            if let Some(q) = &r.queue {
                if vol < 10_000 {
                    for s in r.sound.iter_mut() {
                        *s = (*s as i32 * vol / 10_000) as i16;
                    }
                }
                let _ = q.queue_audio(&r.sound);
            }
        }
        let raw = &mut r.raw;
        let fresh = r.core.fresh_frame(|f| {
            let same =
                matches!(raw, Some((_, w, h, px)) if *w == f.w && *h == f.h && *px == f.pixels);
            if !same {
                if let Some((t, ..)) = raw.take() {
                    unsafe { t.destroy() };
                }
                let fmt = match f.pixels {
                    Pixels::Xrgb8888 => PixelFormatEnum::RGB888,
                    Pixels::Rgb565 => PixelFormatEnum::RGB565,
                    Pixels::Rgb1555 => PixelFormatEnum::RGB555,
                };
                match tc.create_texture_streaming(fmt, f.w, f.h) {
                    Ok(mut t) => {
                        t.set_blend_mode(BlendMode::Blend);
                        set_scale(&t, false);
                        *raw = Some((t, f.w, f.h, f.pixels));
                    }
                    Err(e) => {
                        eprintln!("ora: no texture for the game: {e}");
                        return false;
                    }
                }
            }
            if let Some((t, ..)) = raw {
                let _ = t.update(None, &f.data, f.pitch);
            }
            true
        });
        if fresh == Some(true) {
            r.sharp_stale = true;
        }
    }

    /// Scales the picture up by a whole number into `sharp`, for Fit and Fill.
    fn core_sharpen(&mut self) {
        let mode = self.play.mode;
        let Some(r) = self.play.run.as_mut() else {
            return;
        };
        let Some((raw, w, h, _)) = &r.raw else {
            return;
        };
        if mode == 0 || !r.sharp_stale {
            return;
        }
        let (w, h) = (*w, *h);
        let k = (1080 + h - 1) / h.max(1);
        let k = k.min(4096 / w.max(1)).min(4096 / h.max(1)).max(1);
        let (sw, sh) = (w * k, h * k);
        if !matches!(r.sharp, Some((_, a, b)) if a == sw && b == sh) {
            if let Some((t, ..)) = r.sharp.take() {
                unsafe { t.destroy() };
            }
            match self
                .g
                .tc
                .create_texture_target(PixelFormatEnum::ARGB8888, sw, sh)
            {
                Ok(mut t) => {
                    t.set_blend_mode(BlendMode::Blend);
                    set_scale(&t, true);
                    r.sharp = Some((t, sw, sh));
                }
                Err(e) => {
                    eprintln!("ora: no texture for scaling: {e}");
                    return;
                }
            }
        }
        if let Some((t, ..)) = r.sharp.as_mut() {
            let _ = self.g.canvas.with_texture_canvas(t, |c| {
                let _ = c.copy(raw, None, None);
            });
        }
        r.sharp_stale = false;
    }

    /// Writes a save state (and a screenshot beside it) for game `g`: `ext` is `state3`,
    /// `resume` and so on. Returns false if it couldn't.
    fn state_write(&self, g: usize, ext: &str) -> bool {
        let (Some(r), Some(path)) = (&self.play.run, self.m.save_file(g, ext)) else {
            return false;
        };
        let Some(data) = r.core.save_state() else {
            return false;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = retro::write_synced(&path, &data) {
            eprintln!("ora: can't write {}: {e}", path.display());
            return false;
        }
        let aspect = r.core.aspect;
        if let Some((rgba, w, h)) = r.core.frame(|f| shot_pixels(f, aspect)) {
            let png = path.with_extension(format!("{ext}.png"));
            if let Err(e) = image::save_buffer(&png, &rgba, w, h, image::ColorType::Rgba8) {
                eprintln!("ora: can't write {}: {e}", png.display());
            }
        }
        true
    }

    /// Loads a save state into the running core. The stand-in always "loads".
    fn state_read(&mut self, g: usize, ext: &str) -> bool {
        let path = self.m.save_file(g, ext);
        let Some(r) = self.play.run.as_mut() else {
            return true;
        };
        path.and_then(|p| std::fs::read(p).ok())
            .is_some_and(|d| r.core.load_state(&d))
    }

    /// The screenshot saved with a state, if there is one.
    fn shot_file(&self, g: usize, ext: &str) -> Option<PathBuf> {
        let p = self.m.save_file(g, ext)?;
        let png = p.with_extension(format!("{ext}.png"));
        png.exists().then_some(png)
    }

    /// A tap on the Quick menu or its save slots: focuses what is under it. Some(true) if
    /// that already had the focus.
    pub(super) fn quick_tap(&mut self, x: f32, y: f32) -> Option<bool> {
        if self.play.slots.is_some() {
            return self.slots_tap(x, y);
        }
        let i = (0..SPANS.len()).find(|&i| tile(i, 0.0).contains(x, y))?;
        let was = self.play.focus == i;
        self.play.focus = i;
        self.play.col = SPANS[i].1;
        Some(was)
    }

    /// A tap on a save slot: focuses it. Some(true) if it already had the focus.
    pub(super) fn slots_tap(&mut self, x: f32, y: f32) -> Option<bool> {
        let s = self.play.slots.as_mut()?;
        if s.saved.is_some() {
            return None;
        }
        let i = (0..s.list.len()).find(|&i| slot_rect(i, 0.0).contains(x, y))?;
        let was = s.focus == i;
        s.focus = i;
        s.confirm = None;
        Some(was)
    }

    /// While the slots are open: the ring and lift go to the focused one. False if closed.
    pub(super) fn slots_ring(&mut self) -> bool {
        let Some(s) = &self.play.slots else {
            return false;
        };
        let (id, target) = (31_000 + s.focus as u32, slot_rect(s.focus, 0.0).scaled(1.05));
        self.lifts.focus(Some(id));
        self.ring_target = Some(target);
        true
    }

    /// Load's hints, or Save's for the focused slot.
    pub(super) fn slots_hints(&mut self) {
        let Some(s) = &self.play.slots else {
            return;
        };
        let a = match s.list.get(s.focus) {
            _ if s.load => "Load",
            Some(Slot::Used(_)) => "Overwrite",
            _ => "Save",
        };
        self.hints(&[("B", "Back"), ("A", a)]);
    }

    /// True while the save slots are open.
    pub(super) fn slots_open_now(&self) -> bool {
        self.play.slots.is_some()
    }

    /// How far the slots have faded in, 0 to 1.
    pub(super) fn slots_shown(&self) -> f32 {
        self.play.slots_vis.eased()
    }

    pub(super) fn quick_open(&mut self) {
        let p = &mut self.play;
        p.focus = RESUME;
        p.grid = Fade::new(0.0, 180.0, 120.0);
        p.grid_at = Some(self.now + Duration::from_millis(60));
        p.blur.set(true);
        p.menu.set(true);
        p.slots = None;
        p.slots_vis = Fade::new(0.0, 180.0, 120.0);
        p.frame.set(p.menu_rect());
        if let Some(r) = &p.run {
            r.core.save_sram();
            if let Some(q) = &r.queue {
                q.pause();
                q.clear();
            }
        }
        self.go(Screen::Quick);
    }

    pub(super) fn quick_close(&mut self) {
        let p = &mut self.play;
        p.grid.set(false);
        p.grid_at = None;
        p.blur.set(false);
        p.menu.set(false);
        p.slots = None;
        p.slots_vis.set(false);
        p.frame.set(p.game_rect());
        if let Some(r) = p.run.as_mut() {
            r.last = self.now;
            r.acc = 0.0;
            if let Some(q) = &r.queue {
                q.resume();
            }
        }
        self.go(Screen::Game);
    }

    fn quick_level(&self, i: usize) -> u8 {
        self.settings.level(if i == VOLUME {
            Id::Volume
        } else {
            Id::Brightness
        })
    }

    pub(super) fn quick_press(&mut self, p: Press) {
        if self.play.slots.is_some() {
            self.slots_press(p);
            return;
        }
        let f = self.play.focus;
        let (row, _, _) = SPANS[f];
        match p.b {
            Button::Left | Button::Right => {
                let dir: i32 = if p.b == Button::Left { -1 } else { 1 };
                if f == VOLUME || f == BRIGHTNESS {
                    let v = self.quick_level(f) as i32 + 5 * dir;
                    if !(0..=100).contains(&v) {
                        if !p.repeat {
                            self.bump(p.b);
                        }
                        return;
                    }
                    let id = if f == VOLUME {
                        Id::Volume
                    } else {
                        Id::Brightness
                    };
                    self.settings.set_level(id, v as u8);
                    self.settings_changed(id);
                    return;
                }
                let next = (0..SPANS.len()).find(|&j| {
                    SPANS[j].0 == row && {
                        let here = SPANS[f].1 as i32;
                        let there = SPANS[j].1 as i32;
                        if dir < 0 {
                            SPANS[j].2 as i32 == here
                        } else {
                            there == SPANS[f].2 as i32
                        }
                    }
                });
                match next {
                    Some(j) => {
                        self.play.focus = j;
                        self.play.col = SPANS[j].1;
                    }
                    None => {
                        if !p.repeat {
                            self.bump(p.b);
                        }
                    }
                }
            }
            Button::Up | Button::Down => {
                let next_row = if p.b == Button::Up {
                    row.checked_sub(1)
                } else {
                    Some(row + 1).filter(|&r| r < ROW_H.len())
                };
                let Some(nr) = next_row else {
                    if !p.repeat {
                        self.bump(p.b);
                    }
                    return;
                };
                // Back to the column focus came from.
                let col = self.play.col;
                let j = (0..SPANS.len())
                    .filter(|&j| SPANS[j].0 == nr)
                    .find(|&j| SPANS[j].1 <= col && col < SPANS[j].2)
                    .unwrap_or_else(|| (0..SPANS.len()).find(|&j| SPANS[j].0 == nr).unwrap_or(0));
                self.play.focus = j;
            }
            Button::A if !p.repeat => match f {
                RESUME => self.quick_close(),
                SAVE => self.slots_open(false),
                LOAD => {
                    let g = self.play.game.unwrap_or(0);
                    if self.m.saves_newest(g).is_empty() {
                        self.bump(Button::Right);
                    } else {
                        self.slots_open(true);
                    }
                }
                SCREEN => {
                    let p = &mut self.play;
                    p.mode = (p.mode + 1) % MODES.len();
                    p.frame.set(p.menu_rect());
                    self.conf.set("screen_mode", MODE_KEYS[self.play.mode]);
                    self.conf_dirty = Some(self.now);
                }
                PERFORMANCE => {
                    let i = (self.settings.choice(Id::Performance) + 1) % power::PERFORMANCE.len();
                    self.settings.set_value(Id::Performance, i, false);
                    self.settings_changed(Id::Performance);
                }
                SETTINGS => self.settings_open(From::Quick),
                QUIT => self.quit_game(),
                _ => {}
            },
            Button::B if !p.repeat => self.quick_close(),
            _ => {}
        }
    }

    /// The game the save slots are for: the running one, or Detail's.
    fn slots_game(&self) -> usize {
        self.play.game.unwrap_or(self.detail.game)
    }

    /// Opens the slots: Load (the Resume point, then saves newest first) or Save (all eight).
    /// Detail opens Load before the game runs.
    pub(super) fn slots_open(&mut self, load: bool) {
        let g = self.slots_game();
        let saves = &self.m.games[g].saves;
        let (list, focus) = if load {
            let game = &self.m.games[g];
            let mut v = Vec::new();
            if game.resume || game.path.is_none() {
                v.push(Slot::Resume);
            }
            v.extend(self.m.saves_newest(g).into_iter().map(Slot::Used));
            (v, 0)
        } else {
            let v: Vec<Slot> = (0..SLOTS)
                .map(|i| {
                    if saves[i].is_some() {
                        Slot::Used(i)
                    } else {
                        Slot::Empty(i)
                    }
                })
                .collect();
            // The first empty slot, else the oldest.
            let f = (0..SLOTS)
                .find(|&i| saves[i].is_none())
                .or_else(|| (0..SLOTS).min_by_key(|&i| saves[i].map_or(0, |s| s.at)))
                .unwrap_or(0);
            (v, f)
        };
        self.play.slots = Some(Slots {
            load,
            list,
            focus,
            confirm: None,
            saved: None,
            pop: Spring::unit(1.0, BOUNCE),
        });
        self.play.slots_vis = Fade::new(0.0, 180.0, 120.0);
        self.play.slots_vis.set(true);
        self.play.grid.set(false);
        self.ring_snap = true;
    }

    pub(super) fn slots_close(&mut self) {
        let p = &mut self.play;
        p.slots = None;
        p.slots_vis.set(false);
        p.grid.set(true);
        self.ring_snap = true;
    }

    pub(super) fn slots_press(&mut self, p: Press) {
        let now = self.now;
        let g = self.slots_game();
        let Some(s) = &mut self.play.slots else {
            return;
        };
        if s.saved.is_some() {
            return;
        }
        let n = s.list.len();
        let f = s.focus;
        let next = match p.b {
            Button::Left if f % 4 > 0 => Some(f - 1),
            Button::Right if f % 4 < 3 && f + 1 < n => Some(f + 1),
            Button::Up if f >= 4 => Some(f - 4),
            Button::Down if f + 4 < n => Some(f + 4),
            Button::Left | Button::Right | Button::Up | Button::Down => None,
            _ => Some(usize::MAX),
        };
        match next {
            Some(usize::MAX) => {}
            Some(i) => {
                s.focus = i;
                s.confirm = None;
                return;
            }
            None => {
                s.confirm = None;
                if !p.repeat {
                    self.bump(p.b);
                }
                return;
            }
        }
        match p.b {
            Button::A if !p.repeat => {
                let slot = s.list[f];
                if s.load {
                    let (ext, label) = match slot {
                        Slot::Resume => {
                            ("resume".to_string(), "Loaded the Resume point".to_string())
                        }
                        Slot::Used(i) | Slot::Empty(i) => {
                            (format!("state{}", i + 1), format!("Loaded slot {}", i + 1))
                        }
                    };
                    // From Detail: start the game from that save.
                    if self.play.game.is_none() {
                        self.play.slots = None;
                        let src = RR::new(480.0, 0.0, 1440.0, 1080.0, 0.0);
                        self.play_launch(g, src, Screen::Detail, Some(&ext));
                        return;
                    }
                    if !self.state_read(g, &ext) {
                        self.toast("Couldn't load that save");
                        return;
                    }
                    self.quick_close();
                    self.toast(&label);
                    return;
                }
                let i = match slot {
                    Slot::Empty(i) => Some(i),
                    Slot::Used(i) if s.confirm.is_some() => Some(i),
                    Slot::Used(_) => {
                        s.confirm = Some(now);
                        None
                    }
                    Slot::Resume => None,
                };
                if let Some(i) = i {
                    let real = self.m.games[g].path.is_some();
                    if real && !self.state_write(g, &format!("state{}", i + 1)) {
                        self.toast("Couldn't save");
                        return;
                    }
                    let Some(s) = &mut self.play.slots else {
                        return;
                    };
                    s.confirm = None;
                    s.saved = Some((i, now));
                    s.list[f] = Slot::Used(i);
                    s.pop.jump(0.9);
                    s.pop.set(1.0);
                    let shot = self.m.games[g].art;
                    self.m.games[g].saves[i] = Some(Save {
                        at: minutes_now(),
                        shot,
                        real,
                    });
                }
            }
            Button::B if !p.repeat => self.slots_close(),
            _ => {}
        }
    }

    /// Quit asks nothing: it saves the Resume point and the frame flies into Home's
    /// first Continue card.
    fn quit_game(&mut self) {
        let Some(g) = self.play.game.take() else {
            return;
        };
        let played = match &self.play.run {
            Some(r) => {
                self.state_write(g, "resume");
                (r.played / 60.0).ceil() as u32
            }
            None => 15,
        };
        self.run_end();
        if self.m.games[g].path.is_some() {
            self.m.read_saves(g);
        }
        let game = &mut self.m.games[g];
        game.resume = true;
        game.minutes += played;
        let art = game.art;
        self.m.save_data();
        self.m.recent.retain(|&x| x != g);
        self.m.recent.insert(0, g);
        let from = self.play.frame.get();
        let to = self.home_first_card();
        let mut fly = RectSpring::new(GLIDE);
        fly.jump(from);
        fly.set(to);
        self.play.fly = Some((art, fly));
        self.play.slots = None;
        self.play.grid.set(false);
        self.play.menu.set(false);
        self.bd_want = Some(art);
        self.go(Screen::Home);
        self.home_enter(false);
    }

    pub(super) fn play_update(&mut self) {
        let now = self.now;
        let p = &mut self.play;
        if p.game.is_none() {
            return;
        }
        let g = p.game.unwrap_or(0);
        if self.m.games[g].path.is_some() {
            // The core starts once the frame has begun to grow.
            if !p.loaded && p.run.is_none() && now - p.started >= Duration::from_millis(250) {
                self.core_start(g);
                if self.play.game.is_none() {
                    return;
                }
            }
            if self.screen == Screen::Game && !self.ov_open {
                self.core_run();
            }
            self.core_sharpen();
            let in_game = self.screen == Screen::Game;
            let p = &mut self.play;
            let size = p
                .run
                .as_ref()
                .and_then(|r| r.raw.as_ref().map(|t| (r.core.aspect, t.2)));
            if let Some((aspect, h)) = size {
                if !p.loaded {
                    p.loaded = true;
                    p.loaded_at = Some(now);
                    p.first.set(true);
                    p.blur.set(false);
                }
                if (aspect, h) != (p.aspect, p.src_h) {
                    p.aspect = aspect;
                    p.src_h = h;
                    let to = if in_game {
                        p.game_rect()
                    } else {
                        p.menu_rect()
                    };
                    p.frame.set(to);
                }
            }
        } else if !p.loaded && now - p.started >= Duration::from_millis(1000) {
            // The stand-in "core" draws its first frame after a second.
            p.loaded = true;
            p.loaded_at = Some(now);
            p.first.set(true);
            p.blur.set(false);
            self.toast("Stand-in game · Home opens the menu");
        }
        let p = &mut self.play;
        if p.grid_at.is_some_and(|t| now >= t) {
            p.grid_at = None;
            p.grid.set(true);
        }
        if let Some(s) = &mut p.slots {
            if s.confirm.is_some_and(|t| now - t > Duration::from_secs(2)) {
                s.confirm = None;
            }
        }
        // After a save: back to the menu on Resume, with a toast.
        let saved = p
            .slots
            .as_ref()
            .and_then(|s| s.saved)
            .filter(|(_, t)| now - *t > Duration::from_millis(650));
        if let Some((i, _)) = saved {
            self.slots_close();
            self.play.focus = RESUME;
            self.toast(&format!("Saved to slot {}", i + 1));
        }

        if self.screen == Screen::Game {
            self.lifts.focus(None);
            self.ring_target = None;
            return;
        }
        if self.slots_ring() {
            return;
        }
        let f = self.play.focus;
        self.lifts.focus(Some(30_000 + f as u32));
        self.ring_target = Some(tile(f, 0.0).scaled(1.03));
    }

    pub(super) fn play_step(&mut self, dt: f32) -> bool {
        let p = &mut self.play;
        let mut busy = p.frame.step(dt);
        busy |= p.first.step(dt);
        busy |= p.blur.step(dt);
        busy |= p.menu.step(dt);
        busy |= p.grid.step(dt);
        busy |= p.slots_vis.step(dt);
        if let Some(s) = &mut p.slots {
            busy |= s.pop.step(dt);
            busy |= s.confirm.is_some() || s.saved.is_some();
        }
        if let Some((_, f)) = &mut p.fly {
            if !f.step(dt) {
                p.fly = None;
            }
            busy = true;
        }
        busy |= p.game.is_some() && !p.loaded;
        busy |= p.run.is_some() && self.screen == Screen::Game;
        busy |= p.grid_at.is_some();
        busy
    }

    pub(super) fn play_draw_fly(&mut self) {
        let now = self.now;
        let Some((art, f)) = &self.play.fly else {
            return;
        };
        let (art, r) = (*art, f.get());
        if let Some((tex, _)) = self.a.art(art, 1440, 1080, now) {
            self.g.tex_rr(tex, r, [0.0, 0.0, 1.0, 1.0], white(1.0));
        }
    }

    pub(super) fn play_draw(&mut self) {
        let Some(g) = self.play.game else {
            return;
        };
        let now = self.now;
        let base = self.g.alpha;
        let art = self.m.games[g].art;
        let p = &self.play;
        let menu = p.menu.eased();
        let sv = p.slots_vis.eased();
        let fr = p.frame.get();
        let first = p.first.eased();
        let mode = p.mode;
        let mbox = p.menu_box();

        // The frame: dimmed to 50% while loading, sharp once the first frame arrives.
        self.g.alpha = base * (1.0 - sv);
        if menu > 0.0 {
            if mode == 0 {
                self.g.fill_rr(mbox, black(menu));
            }
            self.g.shadow(fr, 32.0, 80.0, 0.45 * menu);
        }
        match self.play.run.as_ref().and_then(|r| r.texture(mode)) {
            Some(tex) => {
                // The launch art, dimmed, gives way to the game's own picture.
                if first < 1.0 {
                    if let Some((art_tex, f)) = self.a.art(art, 1440, 1080, now) {
                        let dim = [0.5, 0.5, 0.5, f * (1.0 - first)];
                        self.g.tex_rr(art_tex, fr, [0.0, 0.0, 1.0, 1.0], dim);
                    }
                }
                self.g.tex_rr(tex, fr, [0.0, 0.0, 1.0, 1.0], white(first));
            }
            None => {
                let k = if self.m.games[g].path.is_some() {
                    0.5
                } else {
                    0.5 + 0.5 * first
                };
                if let Some((tex, f)) = self.a.art(art, 1440, 1080, now) {
                    self.g.tex_rr(tex, fr, [0.0, 0.0, 1.0, 1.0], [k, k, k, f]);
                }
            }
        }
        if menu > 0.0 {
            self.g.stroke_rr(fr, -1.5, 0.0, &|_, _| white(0.12 * menu));
        }
        // The spinner, if the core hasn't drawn 400 ms after A.
        let t = (now - self.play.started).as_secs_f32() * 1000.0;
        let sa = ((t - 400.0) / 150.0).clamp(0.0, 1.0) * (1.0 - first);
        if sa > 0.0 {
            self.g.alpha = base * sa;
            self.glass(RR::new(912.0, 884.0, 96.0, 96.0, 48.0), false);
            let s = self.secs();
            self.spinner(960.0, 932.0, 24.0, 6.0, s);
        }
        self.g.alpha = base;

        let grid = self.play.grid.eased();
        if grid > 0.0 {
            self.g.alpha = base * grid;
            self.quick_grid_draw(24.0 * (1.0 - grid));
            self.g.alpha = base;
        }
        if sv > 0.0 {
            self.g.alpha = base * sv;
            self.slots_draw(24.0 * (1.0 - sv));
            self.g.alpha = base;
        }
        if self.screen == Screen::Quick {
            let on_slider = matches!(self.play.focus, VOLUME | BRIGHTNESS);
            if self.play.slots.is_some() {
                self.slots_hints();
            } else if on_slider {
                self.hints(&[(LR, "Adjust"), ("B", "Resume")]);
            } else {
                self.hints(&[("B", "Resume"), ("A", "Select")]);
            }
        }
    }

    fn quick_grid_draw(&mut self, rise: f32) {
        let now = self.now;
        let g = self.play.game.unwrap_or(0);
        let focus = self.play.focus;
        let open = self.play.slots.is_none() && self.screen == Screen::Quick;
        for i in 0..SPANS.len() {
            let on = open && i == focus;
            let lift = 1.0 + 0.03 * self.lifts.get(30_000 + i as u32);
            let mut r = tile(i, rise).scaled(lift);
            if on {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            let cy = r.cy();
            match i {
                RESUME => {
                    self.g.fill_rr(r, white(1.0));
                    let lw = self.t.measure("Resume", RESUME_ST);
                    let x0 = r.cx() - (36.0 + 18.0 + lw) / 2.0;
                    self.icon(Icon::Play, x0, cy - 18.0, 36.0, black(1.0));
                    self.t.draw(
                        &mut self.g,
                        "Resume",
                        RESUME_ST,
                        x0 + 36.0 + 18.0,
                        cy - 22.0,
                        black(1.0),
                    );
                }
                SAVE | LOAD => {
                    let base = self.g.alpha;
                    let latest = self.m.saves_newest(g).first().copied();
                    let disabled = i == LOAD && latest.is_none();
                    if disabled {
                        self.g.alpha = base * 0.4;
                    }
                    if let Some(slot) = latest.filter(|_| i == LOAD) {
                        // The latest save shows behind its label.
                        let sv = self.m.games[g].saves[slot].unwrap();
                        let png = sv
                            .real
                            .then(|| self.shot_file(g, &format!("state{}", slot + 1)))
                            .flatten();
                        let tex = match &png {
                            _ if self.saver => None,
                            Some(png) => self.a.shot(png, 364, ROW_H[1] as u32, now),
                            None => self.a.art(sv.shot, 364, ROW_H[1] as u32, now),
                        };
                        if self.saver {
                            self.g.fill_rr(r, hex(0x222226, 1.0));
                        } else if let Some((tex, f)) = tex {
                            self.g.tex_rr(tex, r, [0.0, 0.0, 1.0, 1.0], white(f));
                        }
                        self.g.fill_rr_v(r, &|fy| black(0.2 + 0.58 * fy));
                        if on {
                            self.g.fill_rr(r, white(0.08));
                        }
                        self.g.stroke_rr(r, -1.5, 0.0, &|_, _| white(0.14));
                    } else {
                        self.card_surface(r, on, false);
                    }
                    let ic = if i == SAVE { Icon::Save } else { Icon::Load };
                    self.icon(ic, r.x + 30.0, r.y + 26.0, 44.0, white(1.0));
                    let label = if i == SAVE { "Save" } else { "Load" };
                    self.t.draw(
                        &mut self.g,
                        label,
                        BIG,
                        r.x + 30.0,
                        r.y + r.h - 26.0 - 40.0,
                        white(1.0),
                    );
                    self.g.alpha = base;
                }
                VOLUME | BRIGHTNESS => {
                    self.card_surface(r, on, false);
                    let v = self.quick_level(i) as f32 / 100.0;
                    self.g.bar_fill(r, v, white(1.0));
                    let ic = if i == VOLUME { Icon::Volume } else { Icon::Sun };
                    self.icon(ic, r.x + 30.0, cy - 20.0, 40.0, black(1.0));
                }
                SCREEN | PERFORMANCE => {
                    // A cycles: icon, the current choice, and a dot for each.
                    self.card_surface(r, on, false);
                    let (ic, now_i, label) = if i == SCREEN {
                        (Icon::Screen, self.play.mode, MODES[self.play.mode])
                    } else {
                        let p = self.settings.choice(Id::Performance);
                        (Icon::Chip, p, power::PERFORMANCE[p])
                    };
                    self.icon(ic, r.x + 28.0, cy - 20.0, 40.0, white(1.0));
                    self.t.draw(
                        &mut self.g,
                        label,
                        SMALL,
                        r.x + 28.0 + 40.0 + 16.0,
                        cy - 18.0,
                        white(1.0),
                    );
                    for d in 0..3 {
                        let x = r.x + r.w - 28.0 - 46.0 + d as f32 * 18.0;
                        let a = if d == now_i { 1.0 } else { 0.3 };
                        self.g
                            .fill_rr(RR::new(x, cy - 5.0, 10.0, 10.0, 5.0), white(a));
                    }
                }
                _ => {
                    self.card_surface(r, on, false);
                    let (ic, label, c) = if i == SETTINGS {
                        (Icon::Settings, "Settings", white(1.0))
                    } else {
                        (Icon::Quit, "Quit", hex(CORAL, 1.0))
                    };
                    self.icon(ic, r.x + 28.0, cy - 18.0, 36.0, c);
                    self.t.draw(
                        &mut self.g,
                        label,
                        SMALL,
                        r.x + 28.0 + 40.0 + 16.0,
                        cy - 18.0,
                        white(1.0),
                    );
                }
            }
        }
        if open {
            self.draw_ring();
        }
    }

    pub(super) fn slots_draw(&mut self, rise: f32) {
        let now = self.now;
        let g = self.slots_game();
        let Some(s) = &self.play.slots else {
            return;
        };
        let load = s.load;
        let list = s.list.clone();
        let focus = s.focus;
        let confirm = s.confirm;
        let saved = s.saved;
        let pop = s.pop.x;
        let title = if load { "Load" } else { "Save" };
        self.t
            .draw(&mut self.g, title, text::TITLE_M, 96.0, 44.0, white(1.0));
        for (k, slot) in list.iter().enumerate() {
            let on = k == focus;
            let lift = 1.0 + 0.05 * self.lifts.get(31_000 + k as u32);
            let mut r = slot_rect(k, rise).scaled(lift);
            let just = saved.is_some_and(|(i, _)| *slot == Slot::Used(i));
            if just {
                r = r.scaled(pop);
            }
            if on {
                r = r.moved(self.bump_x.x, self.bump_y.x);
            }
            let (shot, caption, png) = match *slot {
                Slot::Resume => (
                    Some(self.m.games[g].art),
                    "Resume point".to_string(),
                    self.shot_file(g, "resume"),
                ),
                Slot::Used(i) => {
                    let sv = self.m.games[g].saves[i].unwrap();
                    let png = sv
                        .real
                        .then(|| self.shot_file(g, &format!("state{}", i + 1)));
                    (Some(sv.shot), model::when(sv.at), png.flatten())
                }
                Slot::Empty(_) => (None, String::new(), None),
            };
            match shot {
                Some(shot) => {
                    if !self.saver {
                        self.g.shadow(r, 20.0, 48.0, 0.3);
                    }
                    let (sw, sh) = (SHOT.0 as u32, SHOT.1 as u32);
                    let tex = match &png {
                        Some(png) => self.a.shot(png, sw, sh, now),
                        None => self.a.art(shot, sw, sh, now),
                    };
                    match tex {
                        Some((tex, f)) => {
                            self.g.tex_rr(tex, r, [0.0, 0.0, 1.0, 1.0], white(f));
                        }
                        None => self.g.fill_rr(r, white(0.08)),
                    }
                    self.g.stroke_rr(r, -1.5, 0.0, &|_, _| white(0.12));
                }
                None => {
                    self.card_surface(r, on, false);
                    let c = white(0.55);
                    self.g
                        .fill_rr(RR::new(r.cx() - 12.0, r.cy() - 1.25, 24.0, 2.5, 1.25), c);
                    self.g
                        .fill_rr(RR::new(r.cx() - 1.25, r.cy() - 12.0, 2.5, 24.0, 1.25), c);
                }
            }
            // "Press A again" over a used slot, with an amber bar draining for 2 s.
            if on && !load {
                if let (Some(t), Slot::Used(_)) = (confirm, slot) {
                    self.g.fill_rr(r, black(0.5));
                    self.t.draw_center(
                        &mut self.g,
                        "Press A again",
                        HEAVY,
                        r.cx(),
                        r.cy() - 20.0,
                        white(1.0),
                    );
                    let left = 1.0 - (now - t).as_secs_f32() / 2.0;
                    let track = RR::new(r.x + 24.0, r.y + r.h - 32.0, r.w - 48.0, 8.0, 4.0);
                    self.g.fill_rr(track, white(0.25));
                    self.g.fill_rr(
                        RR::new(track.x, track.y, (track.w * left).max(8.0), 8.0, 4.0),
                        hex(AMBER, 1.0),
                    );
                }
            }
            if let Some((_, t)) = saved.filter(|_| just) {
                let fl = 1.0 - (now - t).as_secs_f32() / 0.08;
                if fl > 0.0 {
                    self.g.fill_rr(r, white(fl));
                }
            }
            if !caption.is_empty() {
                let c = if on { white(1.0) } else { white(0.72) };
                self.t
                    .draw(&mut self.g, &caption, text::META, r.x, r.y + r.h + 14.0, c);
            }
        }
        self.draw_ring();
    }
}

/// A frame as RGBA at its display aspect, for a save's screenshot.
fn shot_pixels(f: &retro::Frame, aspect: f32) -> (Vec<u8>, u32, u32) {
    let src = retro::to_rgba(f);
    let h = f.h.max(1);
    let w = ((h as f32 * aspect).round() as u32).max(1);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let sx = (x * f.w / w).min(f.w - 1);
            let i = ((y * f.w + sx) * 4) as usize;
            out.extend_from_slice(&src[i..i + 4]);
        }
    }
    (out, w, h)
}
