//! ora: the console interface for the Retroid Pocket 5.
//!
//! On Windows it runs in a window scaled from 1920×1080 (F11 for fullscreen).
//! On the handheld, `--device` runs it full screen on KMS/DRM, turned to suit the panel.
//!
//! Debug keys: F3 reduce transparency, F4 a 5% battery, F11 fullscreen. `--empty` starts with an
//! empty library.
//!
//! Settings, favorites and play time are kept in `--data <dir>` (`/ora/system` on the
//! handheld; next to the games folder with `--games`).
//!
//! Games: `--games <dir>` scans `<dir>/<console id>/` (nes, snes, gb, gba, genesis, ps1, n64)
//! instead of the made-up library, with saves in `--saves <dir>`. Cores come from
//! `--cores <dir>`, or `--core <file>` runs every game in one core; `--bios <dir>` holds BIOS
//! files. On the handheld these default to the ORA partition and `/usr/lib/libretro`.
//!
//! For screenshots without a person at the keys:
//! `ora --1x --press Down,Right,A --shot out.png` presses each button 300 ms apart once
//! the splash is done, waits for everything to settle, saves the frame and quits.
//! `--at 900` saves the frame that many milliseconds after the last press instead.
//! `Tap:x:y` in the list taps there (in the 1920×1080 frame).

mod anim;
mod art;
mod assets;
mod gfx;
mod input;
mod model;
mod platform;
mod retro;
mod boxart;
mod clips;
mod fetch;
mod bt;
mod power;
mod share;
mod store;
mod text;
mod ui;
mod update;
mod vector;
mod video;
mod files;
mod usb;
mod wifi;

use sdl2::event::{Event, WindowEvent};
use sdl2::keyboard::Keycode;
use sdl2::video::FullscreenType;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn assets_root() -> PathBuf {
    // Next to the executable on the device; the repo's assets folder while developing.
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("assets")));
    match exe {
        Some(p) if p.exists() => p,
        _ => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"),
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let device = args.iter().any(|a| a == "--device");
    let full = device || args.iter().any(|a| a == "--fullscreen");
    let native = args.iter().any(|a| a == "--1x");
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let shot = arg("--shot");
    let at = arg("--at").and_then(|s| s.parse::<u64>().ok());
    let empty = args.iter().any(|a| a == "--empty");
    // Games, saves and BIOS files live on the card's ORA partition on the handheld.
    let ora = |sub: &str| device.then(|| PathBuf::from("/ora").join(sub));
    let games = arg("--games").map(PathBuf::from).or_else(|| ora("games"));
    let saves = arg("--saves").map(PathBuf::from).or_else(|| ora("saves"));
    let data = arg("--data")
        .map(PathBuf::from)
        .or_else(|| ora("system"))
        .or_else(|| games.as_ref().map(|g| g.join("..").join("system")));
    let conf = store::Conf::load(data.as_deref());
    let emu = ui::Emu {
        cores: arg("--cores")
            .map(PathBuf::from)
            .or_else(|| device.then(|| PathBuf::from("/usr/lib/libretro"))),
        force: arg("--core").map(PathBuf::from),
        system: arg("--bios")
            .map(PathBuf::from)
            .or_else(|| ora("bios"))
            .unwrap_or_else(|| PathBuf::from(".")),
    };
    let model = if empty {
        model::Model::empty()
    } else if let Some(games) = &games {
        let saves = saves
            .clone()
            .unwrap_or_else(|| games.join("..").join("saves"));
        let library = data.as_ref().map(|d| d.join("library.txt"));
        model::Model::scan(games, &saves, library.as_deref())
    } else {
        model::Model::fake()
    };
    let mut script: Vec<Step> = arg("--press")
        .map(|s| s.split(',').filter_map(parse_step).collect())
        .unwrap_or_default();
    script.reverse();

    sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", "1");
    sdl2::hint::set("SDL_RENDER_BATCHING", "1");
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let gc = sdl.game_controller()?;
    let audio = sdl
        .audio()
        .map_err(|e| eprintln!("ora: no sound: {e}"))
        .ok();
    let (w, h) = if device {
        // The panel's own size: the RP5's is 1080×1920, mounted sideways.
        video
            .desktop_display_mode(0)
            .map(|m| (m.w as u32, m.h as u32))
            .unwrap_or((1920, 1080))
    } else if native {
        (1920, 1080)
    } else {
        (960, 540)
    };
    // ORA_ROTATE also works in a window, to check the turned output on a PC.
    let rotate = if device || std::env::var("ORA_ROTATE").is_ok() {
        rotation(w, h)
    } else {
        0
    };
    let touch_rotate = touch_rotation(rotate);
    // A mouse stands in for a finger on a PC.
    if !device {
        sdl2::hint::set("SDL_MOUSE_TOUCH_EVENTS", "1");
    }
    let mut wb = video.window("ora", w, h);
    wb.position_centered().resizable().allow_highdpi();
    if full {
        wb.fullscreen_desktop();
    }
    let window = wb.build().map_err(|e| e.to_string())?;
    let mut canvas = window
        .into_canvas()
        .accelerated()
        .present_vsync()
        .build()
        .map_err(|e| e.to_string())?;
    if rotate == 0 {
        canvas
            .set_logical_size(1920, 1080)
            .map_err(|e| e.to_string())?;
    }
    sdl.mouse().show_cursor(false);

    let g = gfx::Gfx::new(canvas, rotate);
    let assets = assets::Assets::new(assets_root());
    let mut app = ui::App::new(g, assets, model, emu, audio, conf);
    let mut input = input::Input::new(gc);
    let mut events = sdl.event_pump()?;
    let mut presses = Vec::new();
    let mut last = Instant::now();
    let mut busy = true;
    let start = Instant::now();
    let mut next_scripted: Option<Instant> = None;
    let mut last_step = start;
    let mut settled_at: Option<Instant> = None;
    let fps = std::env::var("ORA_FPS").is_ok();
    let (mut frames, mut work, mut worst, mut since) =
        (0u32, Duration::ZERO, Duration::ZERO, Instant::now());

    'run: loop {
        // Sleep until input when nothing is moving; otherwise run at the display's rate.
        let now = Instant::now();
        let first = if busy {
            events.poll_event()
        } else {
            let wait = input
                .next_wake(now)
                .unwrap_or(Duration::from_secs(1))
                .max(Duration::from_millis(1));
            events.wait_event_timeout(wait.as_millis().min(1000) as u32)
        };
        let now = Instant::now();
        for e in first
            .into_iter()
            .chain(events.poll_iter().collect::<Vec<_>>())
        {
            match &e {
                Event::Quit { .. } => break 'run,
                Event::KeyDown {
                    keycode: Some(Keycode::F11),
                    repeat: false,
                    ..
                } => {
                    let win = app.g.canvas.window_mut();
                    let next = if win.fullscreen_state() == FullscreenType::Off {
                        FullscreenType::Desktop
                    } else {
                        FullscreenType::Off
                    };
                    let _ = win.set_fullscreen(next);
                }
                Event::KeyDown {
                    keycode: Some(k @ (Keycode::F3 | Keycode::F4)),
                    repeat: false,
                    ..
                } => app.debug(if *k == Keycode::F3 { "F3" } else { "F4" }),
                Event::Window {
                    win_event: WindowEvent::SizeChanged(..) | WindowEvent::Resized(..),
                    ..
                } => app.g.update_scale(),
                Event::FingerDown {
                    finger_id, x, y, ..
                } => {
                    let (fx, fy) = ui::to_frame(*x, *y, touch_rotate);
                    app.touch(ui::TouchEv::Down(*finger_id, fx, fy));
                }
                Event::FingerMotion {
                    finger_id, x, y, ..
                } => {
                    let (fx, fy) = ui::to_frame(*x, *y, touch_rotate);
                    app.touch(ui::TouchEv::Move(*finger_id, fx, fy));
                }
                Event::FingerUp {
                    finger_id, x, y, ..
                } => {
                    let (fx, fy) = ui::to_frame(*x, *y, touch_rotate);
                    app.touch(ui::TouchEv::Up(*finger_id, fx, fy));
                }
                _ => input.event(&e, now, &mut presses),
            }
        }
        input.tick(now, &mut presses);
        // Scripted presses start 300 ms after the splash and run 300 ms apart.
        if shot.is_some() && app.ready() {
            let due = *next_scripted.get_or_insert(now + Duration::from_millis(300));
            if now >= due && !script.is_empty() {
                match script.pop() {
                    Some(Step::Press(b)) => presses.push(input::Press { b, repeat: false }),
                    Some(Step::Debug(k)) => app.debug(&k),
                    Some(Step::Tap(x, y)) => {
                        app.touch(ui::TouchEv::Down(0, x, y));
                        app.touch(ui::TouchEv::Up(0, x, y));
                    }
                    None => {}
                }
                last_step = now;
                next_scripted = Some(now + Duration::from_millis(300));
            }
        }
        for p in presses.drain(..) {
            app.press(p);
        }
        (input.stick_nav, input.dead_zone) = app.stick_settings();
        app.pad = input.retro_pad();
        if input.active() {
            app.activity();
        }
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;
        busy = app.update(dt, input.repeating());
        input.rumble(app.rumble(), now);
        let t0 = Instant::now();
        app.draw(true);
        if fps {
            let spent = (t0 - now) + (Instant::now() - t0);
            frames += 1;
            work += spent;
            worst = worst.max(spent);
            if since.elapsed() >= Duration::from_secs(1) {
                eprintln!(
                    "{} frames, {:.2} ms average work, {:.2} ms worst",
                    frames,
                    work.as_secs_f64() * 1000.0 / frames as f64,
                    worst.as_secs_f64() * 1000.0
                );
                (frames, work, worst, since) = (0, Duration::ZERO, Duration::ZERO, Instant::now());
            }
        }
        if app.quit {
            break 'run;
        }
        // Never hang a scripted run: save whatever is on screen after 30 s.
        if let Some(path) = &shot {
            if now - start > Duration::from_secs(30) {
                app.draw(false);
                save_shot(&app.g, path)?;
                break 'run;
            }
        }
        if let (Some(path), Some(ms)) = (&shot, at) {
            // A timed shot: that long after the last press (or after start, with none).
            let from = if script.is_empty() && next_scripted.is_some() {
                Some(last_step)
            } else if arg("--press").is_none() {
                Some(start)
            } else {
                None
            };
            if from.is_some_and(|t| now - t >= Duration::from_millis(ms)) {
                app.draw(false);
                save_shot(&app.g, path)?;
                break 'run;
            }
            busy = true;
            continue;
        }
        if let Some(path) = &shot {
            if script.is_empty() && next_scripted.is_some_and(|t| now >= t) {
                let quiet = !busy;
                match (quiet, settled_at) {
                    (true, None) => settled_at = Some(now),
                    (false, _) => settled_at = None,
                    _ => {}
                }
                let timed_out = now - start > Duration::from_secs(20);
                if settled_at.is_some_and(|t| now - t > Duration::from_millis(200)) || timed_out {
                    app.draw(false);
                    save_shot(&app.g, path)?;
                    break 'run;
                }
                busy = true;
            } else {
                busy = true;
            }
        }
    }
    if device && app.quit {
        // Turn off or restart, from the Power sheet. ora-session would only start ora again.
        platform::power_off(app.restart);
    }
    Ok(())
}

/// Degrees to turn the 1920×1080 frame clockwise. `ora.rotate=` on the kernel command line or
/// `ORA_ROTATE` decides; otherwise a portrait panel is turned 270°, which suits a panel whose
/// left side faces up (the RP5's devicetree says `rotation = <270>`).
fn rotation(w: u32, h: u32) -> u32 {
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let given = cmdline
        .split_whitespace()
        .find_map(|a| a.strip_prefix("ora.rotate="))
        .map(str::to_string)
        .or_else(|| std::env::var("ORA_ROTATE").ok());
    match given.and_then(|v| v.trim().parse::<u32>().ok()) {
        Some(r) if r % 90 == 0 => r % 360,
        _ if h > w => 270,
        _ => 0,
    }
}

/// How touches turn: like the picture, unless `ora.touch_rotate=` on the kernel command line
/// or `ORA_TOUCH_ROTATE` says otherwise (for a panel whose touch layer is mounted turned).
fn touch_rotation(rotate: u32) -> u32 {
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    cmdline
        .split_whitespace()
        .find_map(|a| a.strip_prefix("ora.touch_rotate="))
        .map(str::to_string)
        .or_else(|| std::env::var("ORA_TOUCH_ROTATE").ok())
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|r| r % 90 == 0)
        .unwrap_or(rotate)
}

enum Step {
    Press(input::Button),
    Debug(String),
    /// `Tap:x:y`, a finger at x, y in the 1920×1080 frame.
    Tap(f32, f32),
}

fn parse_step(s: &str) -> Option<Step> {
    let s = s.trim();
    if let Some(t) = s.strip_prefix("Tap:") {
        let (x, y) = t.split_once(':')?;
        return Some(Step::Tap(x.parse().ok()?, y.parse().ok()?));
    }
    // W waits one step (300 ms).
    if s == "W" {
        return Some(Step::Debug(s.to_string()));
    }
    if s.starts_with('F') && s.len() > 1 && s[1..].chars().all(|c| c.is_ascii_digit()) {
        return Some(Step::Debug(s.to_string()));
    }
    parse_button(s).map(Step::Press)
}

fn parse_button(s: &str) -> Option<input::Button> {
    use input::Button::*;
    Some(match s.trim() {
        "Up" => Up,
        "Down" => Down,
        "Left" => Left,
        "Right" => Right,
        "A" => A,
        "B" => B,
        "X" => X,
        "Y" => Y,
        "L1" => L1,
        "R1" => R1,
        "L2" => L2,
        "R2" => R2,
        "Start" => Start,
        "Select" => Select,
        "Home" => Home,
        "VolumeUp" => VolumeUp,
        "VolumeDown" => VolumeDown,
        "Power" => Power,
        "PowerHold" => PowerHold,
        _ => return None,
    })
}

/// Saves what was last drawn as a PNG (reads the back buffer, so call right after drawing).
fn save_shot(g: &gfx::Gfx, path: &str) -> Result<(), String> {
    let (w, h) = g.canvas.output_size()?;
    let px = g
        .canvas
        .read_pixels(None, sdl2::pixels::PixelFormatEnum::ABGR8888)?;
    image::save_buffer(path, &px, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())
}
