//! A libretro frontend: loads one core at a time and runs it a frame at a time.
//!
//! Cores are shared libraries (`*_libretro.so` on the handheld, `.dll` on Windows) that
//! call back into the frontend for everything: pixels, sound, buttons and settings. The
//! callbacks carry no context pointer, so their state lives in one global, which is why
//! only one core can be loaded at once.
//!
//! Software-rendered cores only for now: a core asking for OpenGL is refused.

use libloading::Library;
use std::collections::HashMap;
use std::ffi::{c_char, c_uint, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

// --- libretro.h ------------------------------------------------------------------------

const API_VERSION: c_uint = 1;

const ENV_SET_ROTATION: c_uint = 1;
const ENV_GET_OVERSCAN: c_uint = 2;
const ENV_GET_CAN_DUPE: c_uint = 3;
const ENV_SET_MESSAGE: c_uint = 6;
const ENV_SET_PERFORMANCE_LEVEL: c_uint = 8;
const ENV_GET_SYSTEM_DIRECTORY: c_uint = 9;
const ENV_SET_PIXEL_FORMAT: c_uint = 10;
const ENV_SET_INPUT_DESCRIPTORS: c_uint = 11;
const ENV_SET_HW_RENDER: c_uint = 14;
const ENV_GET_VARIABLE: c_uint = 15;
const ENV_SET_VARIABLES: c_uint = 16;
const ENV_GET_VARIABLE_UPDATE: c_uint = 17;
const ENV_GET_RUMBLE_INTERFACE: c_uint = 23;
const ENV_SET_SUPPORT_NO_GAME: c_uint = 18;
const ENV_GET_LIBRETRO_PATH: c_uint = 19;
const ENV_GET_CORE_ASSETS_DIRECTORY: c_uint = 30;
const ENV_GET_SAVE_DIRECTORY: c_uint = 31;
const ENV_SET_SYSTEM_AV_INFO: c_uint = 32;
const ENV_SET_SUBSYSTEM_INFO: c_uint = 34;
const ENV_SET_CONTROLLER_INFO: c_uint = 35;
const ENV_SET_MEMORY_MAPS: c_uint = 36;
const ENV_SET_GEOMETRY: c_uint = 37;
const ENV_GET_USERNAME: c_uint = 38;
const ENV_GET_LANGUAGE: c_uint = 39;
const ENV_SET_SUPPORT_ACHIEVEMENTS: c_uint = 42;
const ENV_SET_SERIALIZATION_QUIRKS: c_uint = 44;
const ENV_GET_AUDIO_VIDEO_ENABLE: c_uint = 47;
const ENV_GET_INPUT_BITMASKS: c_uint = 51;
const ENV_GET_CORE_OPTIONS_VERSION: c_uint = 52;
const ENV_SET_CORE_OPTIONS_DISPLAY: c_uint = 55;
const ENV_GET_INPUT_MAX_USERS: c_uint = 61;
const ENV_SET_CONTENT_INFO_OVERRIDE: c_uint = 65;
const ENV_SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK: c_uint = 69;
const ENV_SET_VARIABLE: c_uint = 70;

const DEVICE_JOYPAD: c_uint = 1;
const DEVICE_ANALOG: c_uint = 5;
const DEVICE_ID_JOYPAD_MASK: c_uint = 256;
const MEMORY_SAVE_RAM: c_uint = 0;

/// Pixel formats a core can ask for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pixels {
    /// 0RGB1555, the default.
    Rgb1555,
    /// XRGB8888.
    Xrgb8888,
    /// RGB565.
    Rgb565,
}

impl Pixels {
    pub fn bytes(self) -> usize {
        match self {
            Pixels::Xrgb8888 => 4,
            _ => 2,
        }
    }
}

/// Buttons in libretro's RetroPad numbering, as bits of `Pad::buttons`.
pub mod joy {
    pub const B: u16 = 1 << 0;
    pub const Y: u16 = 1 << 1;
    pub const SELECT: u16 = 1 << 2;
    pub const START: u16 = 1 << 3;
    pub const UP: u16 = 1 << 4;
    pub const DOWN: u16 = 1 << 5;
    pub const LEFT: u16 = 1 << 6;
    pub const RIGHT: u16 = 1 << 7;
    pub const A: u16 = 1 << 8;
    pub const X: u16 = 1 << 9;
    pub const L: u16 = 1 << 10;
    pub const R: u16 = 1 << 11;
    pub const L2: u16 = 1 << 12;
    pub const R2: u16 = 1 << 13;
}

#[repr(C)]
struct SystemInfo {
    library_name: *const c_char,
    library_version: *const c_char,
    valid_extensions: *const c_char,
    need_fullpath: bool,
    block_extract: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GameGeometry {
    base_width: c_uint,
    base_height: c_uint,
    max_width: c_uint,
    max_height: c_uint,
    aspect_ratio: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SystemTiming {
    fps: f64,
    sample_rate: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SystemAvInfo {
    geometry: GameGeometry,
    timing: SystemTiming,
}

#[repr(C)]
struct GameInfo {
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

#[repr(C)]
struct RumbleInterface {
    set_rumble_state: unsafe extern "C" fn(c_uint, c_uint, u16) -> bool,
}

type EnvFn = unsafe extern "C" fn(c_uint, *mut c_void) -> bool;
type VideoFn = unsafe extern "C" fn(*const c_void, c_uint, c_uint, usize);
type SampleFn = unsafe extern "C" fn(i16, i16);
type BatchFn = unsafe extern "C" fn(*const i16, usize) -> usize;
type PollFn = unsafe extern "C" fn();
type StateFn = unsafe extern "C" fn(c_uint, c_uint, c_uint, c_uint) -> i16;

/// The core's entry points, copied out of the library while it stays loaded.
struct Api {
    deinit: unsafe extern "C" fn(),
    run: unsafe extern "C" fn(),
    get_system_av_info: unsafe extern "C" fn(*mut SystemAvInfo),
    serialize_size: unsafe extern "C" fn() -> usize,
    serialize: unsafe extern "C" fn(*mut c_void, usize) -> bool,
    unserialize: unsafe extern "C" fn(*const c_void, usize) -> bool,
    unload_game: unsafe extern "C" fn(),
    get_memory_data: unsafe extern "C" fn(c_uint) -> *mut c_void,
    get_memory_size: unsafe extern "C" fn(c_uint) -> usize,
}

// --- What the callbacks share -----------------------------------------------------------

/// The latest frame the core drew.
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub pitch: usize,
    pub pixels: Pixels,
    pub data: Vec<u8>,
    /// True until the frontend has shown it.
    pub fresh: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Pad {
    /// RetroPad buttons held (see `joy`).
    pub buttons: u16,
    /// Left stick x, y, then right stick x, y.
    pub sticks: [i16; 4],
}

struct Shared {
    pixels: Pixels,
    frame: Frame,
    audio: Vec<i16>,
    pad: Pad,
    system_dir: CString,
    save_dir: CString,
    lib_path: CString,
    username: CString,
    /// Core options: key to the chosen value (the first one offered, for now).
    vars: HashMap<String, CString>,
    av: Option<SystemAvInfo>,
    /// How hard the first player's motors should run: strong, then weak.
    rumble: [u16; 2],
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Shared) -> R) -> Option<R> {
    let mut s = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    s.as_mut().map(f)
}

/// A core starting or stopping a motor: effect 0 is the strong one, 1 the weak one.
unsafe extern "C" fn set_rumble(port: c_uint, effect: c_uint, strength: u16) -> bool {
    if port != 0 || effect > 1 {
        return false;
    }
    with(|s| s.rumble[effect as usize] = strength).is_some()
}

/// How hard the game wants the motors to run, strong then weak; zero when no game runs.
pub fn rumble() -> [u16; 2] {
    with(|s| s.rumble).unwrap_or_default()
}

unsafe extern "C" fn environment(cmd: c_uint, data: *mut c_void) -> bool {
    // Strip the EXPERIMENTAL (0x10000) and PRIVATE (0x20000) flags.
    let cmd = cmd & 0xffff;
    with(|s| match cmd {
        ENV_GET_CAN_DUPE => {
            if !data.is_null() {
                *(data as *mut bool) = true;
            }
            true
        }
        ENV_SET_PIXEL_FORMAT => {
            let f = *(data as *const c_uint);
            s.pixels = match f {
                0 => Pixels::Rgb1555,
                1 => Pixels::Xrgb8888,
                2 => Pixels::Rgb565,
                _ => return false,
            };
            true
        }
        ENV_GET_SYSTEM_DIRECTORY | ENV_GET_CORE_ASSETS_DIRECTORY => {
            *(data as *mut *const c_char) = s.system_dir.as_ptr();
            true
        }
        ENV_GET_SAVE_DIRECTORY => {
            *(data as *mut *const c_char) = s.save_dir.as_ptr();
            true
        }
        ENV_GET_LIBRETRO_PATH => {
            *(data as *mut *const c_char) = s.lib_path.as_ptr();
            true
        }
        ENV_GET_USERNAME => {
            *(data as *mut *const c_char) = s.username.as_ptr();
            true
        }
        ENV_GET_LANGUAGE => {
            *(data as *mut c_uint) = 0; // English
            true
        }
        ENV_SET_VARIABLES => {
            // "Description; first|second|...": the first value is the default.
            let mut v = data as *const Variable;
            while !v.is_null() && !(*v).key.is_null() {
                let key = CStr::from_ptr((*v).key).to_string_lossy().into_owned();
                let value = CStr::from_ptr((*v).value).to_string_lossy();
                let first = value
                    .split_once(';')
                    .map(|(_, opts)| opts.trim_start())
                    .unwrap_or("")
                    .split('|')
                    .next()
                    .unwrap_or("")
                    .to_string();
                let chosen = default_override(&key).map(str::to_string).unwrap_or(first);
                s.vars
                    .entry(key)
                    .or_insert_with(|| CString::new(chosen).unwrap_or_default());
                v = v.add(1);
            }
            true
        }
        ENV_GET_VARIABLE => {
            let v = data as *mut Variable;
            if v.is_null() || (*v).key.is_null() {
                return false;
            }
            let key = CStr::from_ptr((*v).key).to_string_lossy();
            match s.vars.get(key.as_ref()) {
                Some(val) => {
                    (*v).value = val.as_ptr();
                    true
                }
                None => {
                    (*v).value = std::ptr::null();
                    false
                }
            }
        }
        ENV_SET_VARIABLE => {
            let v = data as *const Variable;
            if v.is_null() || (*v).key.is_null() || (*v).value.is_null() {
                return true;
            }
            let key = CStr::from_ptr((*v).key).to_string_lossy().into_owned();
            let val = CStr::from_ptr((*v).value).to_owned();
            s.vars.insert(key, val);
            true
        }
        ENV_GET_VARIABLE_UPDATE => {
            *(data as *mut bool) = false;
            true
        }
        ENV_GET_CORE_OPTIONS_VERSION => {
            // Version 0: cores fall back to SET_VARIABLES.
            *(data as *mut c_uint) = 0;
            true
        }
        ENV_GET_INPUT_BITMASKS => true,
        ENV_GET_INPUT_MAX_USERS => {
            *(data as *mut c_uint) = 1;
            true
        }
        ENV_GET_AUDIO_VIDEO_ENABLE => {
            if !data.is_null() {
                *(data as *mut i32) = 3; // video and audio
            }
            true
        }
        ENV_GET_OVERSCAN => {
            *(data as *mut bool) = false;
            true
        }
        ENV_SET_GEOMETRY => {
            let g = *(data as *const GameGeometry);
            let mut av = s.av.unwrap_or_default();
            av.geometry = g;
            s.av = Some(av);
            true
        }
        ENV_GET_RUMBLE_INTERFACE => {
            (*(data as *mut RumbleInterface)).set_rumble_state = set_rumble;
            true
        }
        ENV_SET_SYSTEM_AV_INFO => {
            s.av = Some(*(data as *const SystemAvInfo));
            true
        }
        // OpenGL cores aren't supported yet.
        ENV_SET_HW_RENDER => false,
        ENV_SET_ROTATION
        | ENV_SET_MESSAGE
        | ENV_SET_PERFORMANCE_LEVEL
        | ENV_SET_INPUT_DESCRIPTORS
        | ENV_SET_SUPPORT_NO_GAME
        | ENV_SET_SUBSYSTEM_INFO
        | ENV_SET_CONTROLLER_INFO
        | ENV_SET_MEMORY_MAPS
        | ENV_SET_SUPPORT_ACHIEVEMENTS
        | ENV_SET_SERIALIZATION_QUIRKS
        | ENV_SET_CORE_OPTIONS_DISPLAY
        | ENV_SET_CONTENT_INFO_OVERRIDE
        | ENV_SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK => true,
        _ => false,
    })
    .unwrap_or(false)
}

/// Core options ora sets differently from the core's own default.
fn default_override(key: &str) -> Option<&'static str> {
    Some(match key {
        // Game Boy: the original green-tinted screen is a choice; colorize nothing.
        "gambatte_gb_colorization" => "disabled",
        _ => return None,
    })
}

unsafe extern "C" fn video(data: *const c_void, w: c_uint, h: c_uint, pitch: usize) {
    if data.is_null() {
        return; // the same frame again
    }
    with(|s| {
        let row = w as usize * s.pixels.bytes();
        let f = &mut s.frame;
        f.data.resize(row * h as usize, 0);
        let src = data as *const u8;
        for y in 0..h as usize {
            std::ptr::copy_nonoverlapping(
                src.add(y * pitch),
                f.data.as_mut_ptr().add(y * row),
                row,
            );
        }
        f.w = w;
        f.h = h;
        f.pitch = row;
        f.pixels = s.pixels;
        f.fresh = true;
    });
}

unsafe extern "C" fn audio_sample(l: i16, r: i16) {
    with(|s| s.audio.extend_from_slice(&[l, r]));
}

unsafe extern "C" fn audio_batch(data: *const i16, frames: usize) -> usize {
    with(|s| {
        s.audio
            .extend_from_slice(std::slice::from_raw_parts(data, frames * 2));
    });
    frames
}

unsafe extern "C" fn input_poll() {}

unsafe extern "C" fn input_state(port: c_uint, device: c_uint, index: c_uint, id: c_uint) -> i16 {
    if port != 0 {
        return 0;
    }
    with(|s| match device {
        DEVICE_JOYPAD if id == DEVICE_ID_JOYPAD_MASK => s.pad.buttons as i16,
        DEVICE_JOYPAD if id < 16 => ((s.pad.buttons >> id) & 1) as i16,
        DEVICE_ANALOG if index < 2 && id < 2 => s.pad.sticks[(index * 2 + id) as usize],
        _ => 0,
    })
    .unwrap_or(0)
}

// --- A loaded core ------------------------------------------------------------------------

pub struct Core {
    api: Api,
    /// The core's own name, as it reports it ("FCEUmm", "Snes9x" and so on).
    pub name: String,
    pub fps: f64,
    pub sample_rate: f64,
    /// Display aspect ratio of the picture.
    pub aspect: f32,
    sram: Option<PathBuf>,
    /// Kept alive for cores that read the game from memory.
    _rom: Option<Vec<u8>>,
    _rom_path: CString,
    // Last, so it is dropped after everything that points into it.
    _lib: Library,
}

/// Where a core finds BIOS files and writes its own saves.
pub struct Dirs {
    pub system: PathBuf,
    pub saves: PathBuf,
}

impl Core {
    /// Loads `lib` and starts `rom` in it. `sram` is where the game's battery save lives.
    pub fn load(
        lib: &Path,
        rom: &Path,
        sram: Option<PathBuf>,
        dirs: &Dirs,
    ) -> Result<Core, String> {
        {
            let mut s = SHARED.lock().unwrap_or_else(|e| e.into_inner());
            if s.is_some() {
                return Err("another core is still loaded".into());
            }
            let cs = |p: &Path| CString::new(p.to_string_lossy().as_bytes()).unwrap_or_default();
            *s = Some(Shared {
                pixels: Pixels::Rgb1555,
                frame: Frame {
                    w: 0,
                    h: 0,
                    pitch: 0,
                    pixels: Pixels::Rgb1555,
                    data: Vec::new(),
                    fresh: false,
                },
                audio: Vec::new(),
                pad: Pad::default(),
                system_dir: cs(&dirs.system),
                save_dir: cs(&dirs.saves),
                lib_path: cs(lib),
                username: CString::new("ora").unwrap(),
                vars: HashMap::new(),
                av: None,
                rumble: [0; 2],
            });
        }
        match unsafe { Core::start(lib, rom, sram) } {
            Ok(c) => Ok(c),
            Err(e) => {
                *SHARED.lock().unwrap_or_else(|e| e.into_inner()) = None;
                Err(e)
            }
        }
    }

    unsafe fn start(lib_path: &Path, rom: &Path, sram: Option<PathBuf>) -> Result<Core, String> {
        let lib = Library::new(lib_path).map_err(|e| {
            // libloading's own text is only "dlopen failed"; the reason is its source.
            let why = std::error::Error::source(&e).map_or(e.to_string(), |s| s.to_string());
            eprintln!("ora: can't open {}: {why}", lib_path.display());
            format!("can't open the core: {why}")
        })?;
        macro_rules! sym {
            ($name:literal) => {
                *lib.get(concat!($name, "\0").as_bytes())
                    .map_err(|e| format!("the core has no {}: {e}", $name))?
            };
        }
        let api_version: unsafe extern "C" fn() -> c_uint = sym!("retro_api_version");
        if api_version() != API_VERSION {
            return Err("the core speaks a different libretro version".into());
        }
        let set_environment: unsafe extern "C" fn(EnvFn) = sym!("retro_set_environment");
        let set_video: unsafe extern "C" fn(VideoFn) = sym!("retro_set_video_refresh");
        let set_sample: unsafe extern "C" fn(SampleFn) = sym!("retro_set_audio_sample");
        let set_batch: unsafe extern "C" fn(BatchFn) = sym!("retro_set_audio_sample_batch");
        let set_poll: unsafe extern "C" fn(PollFn) = sym!("retro_set_input_poll");
        let set_state: unsafe extern "C" fn(StateFn) = sym!("retro_set_input_state");
        let init: unsafe extern "C" fn() = sym!("retro_init");
        let get_system_info: unsafe extern "C" fn(*mut SystemInfo) = sym!("retro_get_system_info");
        let load_game: unsafe extern "C" fn(*const GameInfo) -> bool = sym!("retro_load_game");
        let set_port: unsafe extern "C" fn(c_uint, c_uint) =
            sym!("retro_set_controller_port_device");
        let api = Api {
            deinit: sym!("retro_deinit"),
            run: sym!("retro_run"),
            get_system_av_info: sym!("retro_get_system_av_info"),
            serialize_size: sym!("retro_serialize_size"),
            serialize: sym!("retro_serialize"),
            unserialize: sym!("retro_unserialize"),
            unload_game: sym!("retro_unload_game"),
            get_memory_data: sym!("retro_get_memory_data"),
            get_memory_size: sym!("retro_get_memory_size"),
        };

        set_environment(environment);
        init();
        set_video(video);
        set_sample(audio_sample);
        set_batch(audio_batch);
        set_poll(input_poll);
        set_state(input_state);

        let mut si = SystemInfo {
            library_name: std::ptr::null(),
            library_version: std::ptr::null(),
            valid_extensions: std::ptr::null(),
            need_fullpath: false,
            block_extract: false,
        };
        get_system_info(&mut si);
        let name = if si.library_name.is_null() {
            "core".to_string()
        } else {
            CStr::from_ptr(si.library_name)
                .to_string_lossy()
                .into_owned()
        };

        let rom_path = CString::new(rom.to_string_lossy().as_bytes()).unwrap_or_default();
        let rom_data = if si.need_fullpath {
            None
        } else {
            Some(std::fs::read(rom).map_err(|e| format!("can't read the game: {e}"))?)
        };
        let info = GameInfo {
            path: rom_path.as_ptr(),
            data: rom_data
                .as_ref()
                .map_or(std::ptr::null(), |d| d.as_ptr() as *const c_void),
            size: rom_data.as_ref().map_or(0, |d| d.len()),
            meta: std::ptr::null(),
        };
        if !load_game(&info) {
            (api.deinit)();
            return Err(format!("{name} couldn't start the game"));
        }
        set_port(0, DEVICE_JOYPAD);

        let mut av = SystemAvInfo::default();
        (api.get_system_av_info)(&mut av);
        let mut core = Core {
            api,
            name,
            fps: 60.0,
            sample_rate: 44100.0,
            aspect: 4.0 / 3.0,
            sram,
            _rom: rom_data,
            _rom_path: rom_path,
            _lib: lib,
        };
        core.apply(av);
        core.load_sram();
        Ok(core)
    }

    fn apply(&mut self, av: SystemAvInfo) {
        let g = av.geometry;
        if av.timing.fps > 1.0 {
            self.fps = av.timing.fps;
        }
        if av.timing.sample_rate > 1000.0 {
            self.sample_rate = av.timing.sample_rate;
        }
        self.aspect = if g.aspect_ratio > 0.0 {
            g.aspect_ratio
        } else if g.base_height > 0 {
            g.base_width as f32 / g.base_height as f32
        } else {
            4.0 / 3.0
        };
    }

    /// Runs one frame with these buttons held.
    pub fn run(&mut self, pad: Pad) {
        with(|s| s.pad = pad);
        unsafe { (self.api.run)() };
        if let Some(av) = with(|s| s.av.take()).flatten() {
            self.apply(av);
        }
    }

    /// Lends the latest frame, if the core has drawn one.
    pub fn frame<R>(&self, f: impl FnOnce(&Frame) -> R) -> Option<R> {
        with(|s| (s.frame.w > 0).then(|| f(&s.frame))).flatten()
    }

    /// Lends the latest frame only if it hasn't been shown yet, and marks it shown.
    pub fn fresh_frame<R>(&self, f: impl FnOnce(&Frame) -> R) -> Option<R> {
        with(|s| {
            if !s.frame.fresh {
                return None;
            }
            s.frame.fresh = false;
            Some(f(&s.frame))
        })
        .flatten()
    }

    /// The sound made since the last call, as interleaved stereo samples.
    pub fn take_audio(&self, out: &mut Vec<i16>) {
        with(|s| {
            out.clear();
            std::mem::swap(out, &mut s.audio);
        });
    }

    /// The whole machine state, for a save state.
    pub fn save_state(&self) -> Option<Vec<u8>> {
        unsafe {
            let n = (self.api.serialize_size)();
            if n == 0 {
                return None;
            }
            let mut buf = vec![0u8; n];
            (self.api.serialize)(buf.as_mut_ptr() as *mut c_void, n).then_some(buf)
        }
    }

    pub fn load_state(&mut self, data: &[u8]) -> bool {
        unsafe { (self.api.unserialize)(data.as_ptr() as *const c_void, data.len()) }
    }

    fn sram(&self) -> Option<&mut [u8]> {
        unsafe {
            let p = (self.api.get_memory_data)(MEMORY_SAVE_RAM) as *mut u8;
            let n = (self.api.get_memory_size)(MEMORY_SAVE_RAM);
            (!p.is_null() && n > 0).then(|| std::slice::from_raw_parts_mut(p, n))
        }
    }

    fn load_sram(&mut self) {
        let Some(path) = self.sram.clone() else {
            return;
        };
        if let (Some(mem), Ok(data)) = (self.sram(), std::fs::read(&path)) {
            let n = mem.len().min(data.len());
            mem[..n].copy_from_slice(&data[..n]);
        }
    }

    /// Writes the battery save, if the game has one.
    pub fn save_sram(&self) {
        let Some(path) = &self.sram else {
            return;
        };
        if let Some(mem) = self.sram() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = write_synced(path, mem) {
                eprintln!("ora: can't write {}: {e}", path.display());
            }
        }
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        self.save_sram();
        unsafe {
            (self.api.unload_game)();
            (self.api.deinit)();
        }
        *SHARED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Writes a file and waits until it is on the card.
pub fn write_synced(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    f.write_all(data)?;
    f.sync_all()
}

/// Converts a frame to RGBA, for screenshots.
pub fn to_rgba(f: &Frame) -> Vec<u8> {
    let mut out = Vec::with_capacity((f.w * f.h * 4) as usize);
    for y in 0..f.h as usize {
        let row = &f.data[y * f.pitch..];
        for x in 0..f.w as usize {
            let (r, g, b) = match f.pixels {
                Pixels::Xrgb8888 => {
                    let p = u32::from_le_bytes(row[x * 4..x * 4 + 4].try_into().unwrap());
                    ((p >> 16) as u8, (p >> 8) as u8, p as u8)
                }
                Pixels::Rgb565 => {
                    let p = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]);
                    let (r, g, b) = ((p >> 11) & 31, (p >> 5) & 63, p & 31);
                    (
                        (r << 3 | r >> 2) as u8,
                        (g << 2 | g >> 4) as u8,
                        (b << 3 | b >> 2) as u8,
                    )
                }
                Pixels::Rgb1555 => {
                    let p = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]);
                    let (r, g, b) = ((p >> 10) & 31, (p >> 5) & 31, p & 31);
                    (
                        (r << 3 | r >> 2) as u8,
                        (g << 3 | g >> 2) as u8,
                        (b << 3 | b >> 2) as u8,
                    )
                }
            };
            out.extend_from_slice(&[r, g, b, 255]);
        }
    }
    out
}
