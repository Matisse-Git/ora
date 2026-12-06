//! A tiny libretro core for trying ora's frontend on a PC, with no real emulator or game.
//!
//! It draws a 320×240 scene: a square that the d-pad moves, a bar per RetroPad button that
//! lights while it is held, and a strip of frame-counter blocks. A held plays a tone. Start
//! counts up a number kept in battery save RAM, so saves can be checked across launches.
//! Save states hold everything.
//!
//! Any file works as the game: its bytes pick the background colour.

use std::ffi::{c_char, c_uint, c_void};
use std::sync::Mutex;

const W: usize = 320;
const H: usize = 240;
const RATE: f64 = 48_000.0;
const FPS: f64 = 60.0;

type EnvFn = unsafe extern "C" fn(c_uint, *mut c_void) -> bool;
type VideoFn = unsafe extern "C" fn(*const c_void, c_uint, c_uint, usize);
type SampleFn = unsafe extern "C" fn(i16, i16);
type BatchFn = unsafe extern "C" fn(*const i16, usize) -> usize;
type PollFn = unsafe extern "C" fn();
type StateFn = unsafe extern "C" fn(c_uint, c_uint, c_uint, c_uint) -> i16;

#[repr(C)]
pub struct SystemInfo {
    library_name: *const c_char,
    library_version: *const c_char,
    valid_extensions: *const c_char,
    need_fullpath: bool,
    block_extract: bool,
}

#[repr(C)]
pub struct AvInfo {
    base_width: c_uint,
    base_height: c_uint,
    max_width: c_uint,
    max_height: c_uint,
    aspect_ratio: f32,
    fps: f64,
    sample_rate: f64,
}

#[repr(C)]
pub struct GameInfo {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}

#[repr(C)]
struct Variable {
    key: *const c_char,
    value: *const c_char,
}

/// Everything a save state holds.
#[derive(Clone, Copy, Default)]
struct Machine {
    x: i32,
    y: i32,
    frame: u32,
    phase: f32,
    bg: [u8; 3],
    start_was: bool,
}

#[derive(Default)]
struct Callbacks {
    env: Option<EnvFn>,
    video: Option<VideoFn>,
    batch: Option<BatchFn>,
    poll: Option<PollFn>,
    state: Option<StateFn>,
}

struct Core {
    cb: Callbacks,
    m: Machine,
    /// Battery save: byte 0 counts Start presses.
    sram: [u8; 64],
    pixels: Vec<u32>,
    tone: f32,
}

static CORE: Mutex<Option<Core>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Core) -> R) -> R {
    let mut c = CORE.lock().unwrap_or_else(|e| e.into_inner());
    let c = c.get_or_insert_with(|| Core {
        cb: Callbacks::default(),
        m: Machine::default(),
        sram: [0; 64],
        pixels: vec![0; W * H],
        tone: 440.0,
    });
    f(c)
}

#[no_mangle]
pub extern "C" fn retro_api_version() -> c_uint {
    1
}

#[no_mangle]
pub extern "C" fn retro_set_environment(f: EnvFn) {
    with(|c| c.cb.env = Some(f));
    // Offer one option, to check the frontend's core options.
    static KEY: &[u8] = b"testcore_tone\0";
    static VALUE: &[u8] = b"Tone; 440|880\0";
    let vars = [
        Variable {
            key: KEY.as_ptr() as *const c_char,
            value: VALUE.as_ptr() as *const c_char,
        },
        Variable {
            key: std::ptr::null(),
            value: std::ptr::null(),
        },
    ];
    unsafe { f(16, vars.as_ptr() as *mut c_void) };
}

#[no_mangle]
pub extern "C" fn retro_set_video_refresh(f: VideoFn) {
    with(|c| c.cb.video = Some(f));
}

#[no_mangle]
pub extern "C" fn retro_set_audio_sample(_: SampleFn) {}

#[no_mangle]
pub extern "C" fn retro_set_audio_sample_batch(f: BatchFn) {
    with(|c| c.cb.batch = Some(f));
}

#[no_mangle]
pub extern "C" fn retro_set_input_poll(f: PollFn) {
    with(|c| c.cb.poll = Some(f));
}

#[no_mangle]
pub extern "C" fn retro_set_input_state(f: StateFn) {
    with(|c| c.cb.state = Some(f));
}

#[no_mangle]
pub extern "C" fn retro_set_controller_port_device(_: c_uint, _: c_uint) {}

#[no_mangle]
pub extern "C" fn retro_init() {}

#[no_mangle]
pub extern "C" fn retro_deinit() {
    *CORE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[no_mangle]
pub unsafe extern "C" fn retro_get_system_info(info: *mut SystemInfo) {
    *info = SystemInfo {
        library_name: b"ora test core\0".as_ptr() as *const c_char,
        library_version: b"1\0".as_ptr() as *const c_char,
        valid_extensions: std::ptr::null(),
        need_fullpath: false,
        block_extract: false,
    };
}

#[no_mangle]
pub unsafe extern "C" fn retro_get_system_av_info(info: *mut AvInfo) {
    *info = AvInfo {
        base_width: W as c_uint,
        base_height: H as c_uint,
        max_width: W as c_uint,
        max_height: H as c_uint,
        aspect_ratio: 4.0 / 3.0,
        fps: FPS,
        sample_rate: RATE,
    };
}

#[no_mangle]
pub unsafe extern "C" fn retro_load_game(game: *const GameInfo) -> bool {
    with(|c| {
        let Some(env) = c.cb.env else {
            return false;
        };
        let mut xrgb8888: c_uint = 1;
        if !env(10, &mut xrgb8888 as *mut c_uint as *mut c_void) {
            return false;
        }
        let mut v = Variable {
            key: b"testcore_tone\0".as_ptr() as *const c_char,
            value: std::ptr::null(),
        };
        if env(15, &mut v as *mut Variable as *mut c_void) && !v.value.is_null() {
            let s = std::ffi::CStr::from_ptr(v.value).to_string_lossy();
            c.tone = s.parse().unwrap_or(440.0);
        }
        // The game's bytes pick the background.
        let mut h: u32 = 2166136261;
        if !game.is_null() && !(*game).data.is_null() {
            let d = std::slice::from_raw_parts((*game).data as *const u8, (*game).size);
            for b in d {
                h = (h ^ *b as u32).wrapping_mul(16777619);
            }
        }
        c.m = Machine {
            x: W as i32 / 2 - 16,
            y: H as i32 / 2 - 16,
            bg: [(h >> 16) as u8 / 3, (h >> 8) as u8 / 3, h as u8 / 3],
            ..Machine::default()
        };
        true
    })
}

#[no_mangle]
pub extern "C" fn retro_load_game_special(_: c_uint, _: *const GameInfo, _: usize) -> bool {
    false
}

#[no_mangle]
pub extern "C" fn retro_unload_game() {}

#[no_mangle]
pub extern "C" fn retro_get_region() -> c_uint {
    0
}

#[no_mangle]
pub extern "C" fn retro_reset() {
    with(|c| c.m.frame = 0);
}

#[no_mangle]
pub extern "C" fn retro_run() {
    let (video, batch, poll, state) = with(|c| (c.cb.video, c.cb.batch, c.cb.poll, c.cb.state));
    if let Some(p) = poll {
        unsafe { p() };
    }
    let held: u16 = match state {
        Some(s) => (0..16).fold(0, |m, id| {
            m | (((unsafe { s(0, 1, 0, id) } != 0) as u16) << id)
        }),
        None => 0,
    };
    let bit = |id: u32| held >> id & 1 == 1;
    let audio = with(|c| {
        let m = &mut c.m;
        m.frame = m.frame.wrapping_add(1);
        let speed = 3;
        if bit(4) {
            m.y -= speed;
        }
        if bit(5) {
            m.y += speed;
        }
        if bit(6) {
            m.x -= speed;
        }
        if bit(7) {
            m.x += speed;
        }
        m.x = m.x.clamp(0, W as i32 - 32);
        m.y = m.y.clamp(16, H as i32 - 48);
        let start = bit(3);
        if start && !m.start_was {
            c.sram[0] = c.sram[0].wrapping_add(1);
        }
        m.start_was = start;

        // Draw.
        let bg = (m.bg[0] as u32) << 16 | (m.bg[1] as u32) << 8 | m.bg[2] as u32;
        c.pixels.fill(bg);
        let rect = |px: &mut Vec<u32>, x: i32, y: i32, w: i32, h: i32, col: u32| {
            for yy in y.max(0)..(y + h).min(H as i32) {
                for xx in x.max(0)..(x + w).min(W as i32) {
                    px[yy as usize * W + xx as usize] = col;
                }
            }
        };
        // A checker border, to see the pixel grid when scaled.
        for i in 0..(W / 8) as i32 {
            let col = if i % 2 == 0 { 0xffffff } else { 0x202020 };
            rect(&mut c.pixels, i * 8, 0, 8, 8, col);
            rect(&mut c.pixels, i * 8, H as i32 - 8, 8, 8, col ^ 0xdfdfdf);
        }
        // One bar per button, lit while held: B Y Select Start Up Down Left Right A X L R L2 R2.
        for id in 0..14 {
            let col = if bit(id) { 0xffd040 } else { 0x404048 };
            rect(
                &mut c.pixels,
                8 + id as i32 * 22,
                H as i32 - 36,
                18,
                20,
                col,
            );
        }
        // Frames counted in binary along the top.
        for b in 0..16 {
            let on = m.frame >> b & 1 == 1;
            let col = if on { 0x40e0a0 } else { 0x303034 };
            rect(&mut c.pixels, W as i32 - 12 - b * 12, 12, 10, 6, col);
        }
        // Start presses (battery save) as a row of dots.
        for i in 0..(c.sram[0] as i32).min(20) {
            rect(&mut c.pixels, 8 + i * 10, 12, 6, 6, 0xff6060);
        }
        rect(&mut c.pixels, m.x, m.y, 32, 32, 0xf0f0f0);
        rect(
            &mut c.pixels,
            m.x + 8,
            m.y + 8,
            16,
            16,
            if bit(8) { 0xff4040 } else { 0x4080ff },
        );

        // Sound: a tone while A is held.
        let n = (RATE / FPS) as usize;
        let mut out = vec![0i16; n * 2];
        if bit(8) {
            for i in 0..n {
                m.phase = (m.phase + c.tone / RATE as f32).fract();
                let s = ((m.phase * std::f32::consts::TAU).sin() * 6000.0) as i16;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        out
    });
    let px = with(|c| c.pixels.clone());
    if let Some(v) = video {
        unsafe {
            v(
                px.as_ptr() as *const c_void,
                W as c_uint,
                H as c_uint,
                W * 4,
            )
        };
    }
    if let Some(b) = batch {
        unsafe { b(audio.as_ptr(), audio.len() / 2) };
    }
}

const STATE: usize = 32;

#[no_mangle]
pub extern "C" fn retro_serialize_size() -> usize {
    STATE
}

#[no_mangle]
pub unsafe extern "C" fn retro_serialize(data: *mut c_void, size: usize) -> bool {
    if size < STATE {
        return false;
    }
    let m = with(|c| c.m);
    let out = std::slice::from_raw_parts_mut(data as *mut u8, STATE);
    out.fill(0);
    out[0..4].copy_from_slice(&m.x.to_le_bytes());
    out[4..8].copy_from_slice(&m.y.to_le_bytes());
    out[8..12].copy_from_slice(&m.frame.to_le_bytes());
    out[12..16].copy_from_slice(&m.phase.to_le_bytes());
    out[16..19].copy_from_slice(&m.bg);
    true
}

#[no_mangle]
pub unsafe extern "C" fn retro_unserialize(data: *const c_void, size: usize) -> bool {
    if size < STATE {
        return false;
    }
    let d = std::slice::from_raw_parts(data as *const u8, STATE);
    let n = |i: usize| [d[i], d[i + 1], d[i + 2], d[i + 3]];
    with(|c| {
        c.m.x = i32::from_le_bytes(n(0));
        c.m.y = i32::from_le_bytes(n(4));
        c.m.frame = u32::from_le_bytes(n(8));
        c.m.phase = f32::from_le_bytes(n(12));
        c.m.bg = [d[16], d[17], d[18]];
    });
    true
}

#[no_mangle]
pub extern "C" fn retro_cheat_reset() {}

#[no_mangle]
pub extern "C" fn retro_cheat_set(_: c_uint, _: bool, _: *const c_char) {}

#[no_mangle]
pub extern "C" fn retro_get_memory_data(id: c_uint) -> *mut c_void {
    if id != 0 {
        return std::ptr::null_mut();
    }
    // The array lives in the static Mutex, so the pointer stays valid while the core is loaded.
    with(|c| c.sram.as_mut_ptr() as *mut c_void)
}

#[no_mangle]
pub extern "C" fn retro_get_memory_size(id: c_uint) -> usize {
    if id == 0 {
        64
    } else {
        0
    }
}
