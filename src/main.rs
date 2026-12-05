//! ora: the console interface for the Retroid Pocket 5.
//!
//! On Windows it runs in a window scaled from 1920×1080 (F11 for fullscreen).
//! On the handheld it runs full screen on KMS/DRM.
//!
//! Debug keys: F3 battery saver, F11 fullscreen.
//!
//! For screenshots without a person at the keys:
//! `ora --1x --press Down,Right,A --shot out.png` presses each button 300 ms apart,
//! waits for everything to settle, saves the frame and quits.

mod anim;
mod art;
mod assets;
mod gfx;
mod input;
mod model;
mod platform;
mod text;
mod ui;
mod vector;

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
    let full = args.iter().any(|a| a == "--fullscreen");
    let native = args.iter().any(|a| a == "--1x");
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let shot = arg("--shot");
    let mut script: Vec<input::Button> = arg("--press")
        .map(|s| s.split(',').filter_map(parse_button).collect())
        .unwrap_or_default();
    script.reverse();

    sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", "1");
    sdl2::hint::set("SDL_RENDER_BATCHING", "1");
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let gc = sdl.game_controller()?;
    let (w, h) = if native { (1920, 1080) } else { (960, 540) };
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
    canvas
        .set_logical_size(1920, 1080)
        .map_err(|e| e.to_string())?;
    sdl.mouse().show_cursor(false);

    let g = gfx::Gfx::new(canvas);
    let assets = assets::Assets::new(assets_root());
    let mut app = ui::App::new(g, assets);
    let mut input = input::Input::new(gc);
    let mut events = sdl.event_pump()?;
    let mut presses = Vec::new();
    let mut last = Instant::now();
    let mut busy = true;
    let start = Instant::now();
    let mut next_scripted = start + Duration::from_millis(900);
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
                    keycode: Some(Keycode::F3),
                    repeat: false,
                    ..
                } => app.toggle_saver(),
                Event::Window {
                    win_event: WindowEvent::SizeChanged(..) | WindowEvent::Resized(..),
                    ..
                } => app.g.update_scale(),
                _ => input.event(&e, now, &mut presses),
            }
        }
        input.tick(now, &mut presses);
        if shot.is_some() && now >= next_scripted {
            if let Some(b) = script.pop() {
                presses.push(input::Press { b, repeat: false });
                next_scripted = now + Duration::from_millis(300);
            }
        }
        for p in presses.drain(..) {
            app.press(p);
        }
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;
        busy = app.update(dt, input.repeating());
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
        if let Some(path) = &shot {
            if script.is_empty() && now >= next_scripted {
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
    Ok(())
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
