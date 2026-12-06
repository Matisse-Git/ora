//! The handheld's buttons, from a keyboard or any game controller.
//!
//! Keyboard: arrows = D-pad, Z = A, X = B, A = X, S = Y, Q / W = L1 / R1, 1 / 2 = L2 / R2,
//! Enter = Start, Right Shift = Select, Esc = Home, - / = = volume, P = power.
//! The handheld's own volume and power keys arrive as keyboard keys too.

use sdl2::controller::{Axis, Button as Pad, GameController};
use sdl2::event::Event;
use sdl2::keyboard::Keycode;
use sdl2::{GameControllerSubsystem, HapticSubsystem, JoystickSubsystem};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    L1,
    R1,
    L2,
    R2,
    Start,
    Select,
    Home,
    VolumeUp,
    VolumeDown,
    /// The power key, pressed and let go within 800 ms.
    Power,
    /// The power key, held 800 ms.
    PowerHold,
}

impl Button {
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Button::Up
                | Button::Down
                | Button::Left
                | Button::Right
                | Button::L1
                | Button::R1
                | Button::L2
                | Button::R2
                | Button::VolumeUp
                | Button::VolumeDown
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Press {
    pub b: Button,
    pub repeat: bool,
}

/// The RP5's built-in gamepad, and its layout in SDL's terms (ROCKNIX's gamecontrollerdb
/// line): SDL has no mapping of its own for it, and its driver reports the face buttons
/// under swapped codes.
const RP5_PAD: &str = "Retroid Pocket Gamepad";
const RP5_MAP: &str = "platform:Linux,a:b1,b:b0,x:b2,y:b3,back:b6,guide:b8,start:b7,    dpleft:b13,dpdown:b12,dpright:b14,dpup:b11,leftshoulder:b4,lefttrigger:a6,    rightshoulder:b5,righttrigger:a7,leftstick:b9,rightstick:b10,leftx:a0,lefty:a1,    rightx:a3,righty:a4,misc1:b15,";

const FIRST: Duration = Duration::from_millis(380);
const STEP: Duration = Duration::from_millis(90);
const FAST: Duration = Duration::from_millis(60);
const FAST_AFTER: Duration = Duration::from_millis(1000);
const POWER_HOLD: Duration = Duration::from_millis(800);

pub struct Input {
    gc: GameControllerSubsystem,
    joy: Option<JoystickSubsystem>,
    pads: Vec<GameController>,
    held: Option<(Button, Instant, Instant)>,
    /// Stick directions currently pushed, so they act like D-pad presses.
    stick: [bool; 4],
    /// Every button held right now, as bits of `Button as u32`.
    down: u32,
    /// Left stick x, y, right stick x, y.
    axes: [i16; 4],
    /// When the power key went down, until it is let go or counts as held.
    power: Option<Instant>,
    /// The left stick moves focus like the D-pad.
    pub stick_nav: bool,
    /// How far a stick moves before it counts, 0 to 1.
    pub dead_zone: f32,
    /// Vibration motors that aren't a controller (the RP5's spmi_haptics), opened the
    /// first time a game rumbles.
    haptic: Option<HapticSubsystem>,
    motors: Option<Vec<Motor>>,
    /// The last strengths sent to the motors, and when.
    rumble_sent: ([u16; 2], Option<Instant>),
}

/// An open SDL haptic device.
struct Motor(*mut sdl2::sys::SDL_Haptic);

impl Drop for Motor {
    fn drop(&mut self) {
        unsafe { sdl2::sys::SDL_HapticClose(self.0) };
    }
}

/// How long one rumble request lasts; requests are renewed well before then.
const RUMBLE_MS: u32 = 2000;
const RUMBLE_RENEW: Duration = Duration::from_millis(1000);

fn key(k: Keycode) -> Option<Button> {
    Some(match k {
        Keycode::Up => Button::Up,
        Keycode::Down => Button::Down,
        Keycode::Left => Button::Left,
        Keycode::Right => Button::Right,
        Keycode::Z => Button::A,
        Keycode::X => Button::B,
        Keycode::A => Button::X,
        Keycode::S => Button::Y,
        Keycode::Q => Button::L1,
        Keycode::W => Button::R1,
        Keycode::Num1 => Button::L2,
        Keycode::Num2 => Button::R2,
        Keycode::Return => Button::Start,
        Keycode::RShift => Button::Select,
        Keycode::Escape => Button::Home,
        Keycode::VolumeUp | Keycode::Equals => Button::VolumeUp,
        Keycode::VolumeDown | Keycode::Minus => Button::VolumeDown,
        _ => return None,
    })
}

fn pad(b: Pad) -> Option<Button> {
    Some(match b {
        Pad::DPadUp => Button::Up,
        Pad::DPadDown => Button::Down,
        Pad::DPadLeft => Button::Left,
        Pad::DPadRight => Button::Right,
        Pad::A => Button::A,
        Pad::B => Button::B,
        Pad::X => Button::X,
        Pad::Y => Button::Y,
        Pad::LeftShoulder => Button::L1,
        Pad::RightShoulder => Button::R1,
        Pad::Start => Button::Start,
        Pad::Back => Button::Select,
        Pad::Guide => Button::Home,
        _ => return None,
    })
}

impl Input {
    pub fn new(gc: GameControllerSubsystem) -> Input {
        let joy = gc.sdl().joystick().ok();
        let haptic = gc.sdl().haptic().ok();
        Input {
            gc,
            joy,
            pads: Vec::new(),
            held: None,
            stick: [false; 4],
            down: 0,
            axes: [0; 4],
            power: None,
            stick_nav: true,
            dead_zone: 0.15,
            haptic,
            motors: None,
            rumble_sent: ([0; 2], None),
        }
    }

    fn down(&mut self, b: Button, now: Instant, out: &mut Vec<Press>) {
        self.down |= 1 << b as u32;
        out.push(Press { b, repeat: false });
        if b.repeats() {
            self.held = Some((b, now, now));
        }
    }

    fn up(&mut self, b: Button) {
        self.down &= !(1 << b as u32);
        if matches!(self.held, Some((h, _, _)) if h == b) {
            self.held = None;
        }
    }

    pub fn event(&mut self, e: &Event, now: Instant, out: &mut Vec<Press>) {
        match e {
            Event::KeyDown {
                keycode: Some(Keycode::Power | Keycode::P),
                repeat: false,
                ..
            } => self.power = Some(now),
            Event::KeyUp {
                keycode: Some(Keycode::Power | Keycode::P),
                ..
            } => {
                // Let go before it counted as held: a press.
                if self.power.take().is_some() {
                    out.push(Press {
                        b: Button::Power,
                        repeat: false,
                    });
                }
            }
            Event::KeyDown {
                keycode: Some(k),
                repeat: false,
                ..
            } => {
                if let Some(b) = key(*k) {
                    self.down(b, now, out);
                }
            }
            Event::KeyUp {
                keycode: Some(k), ..
            } => {
                if let Some(b) = key(*k) {
                    self.up(b);
                }
            }
            Event::JoyDeviceAdded { which, .. } => self.joystick_added(*which),
            Event::ControllerDeviceAdded { which, .. } => self.open(*which),
            Event::ControllerDeviceRemoved { which, .. } => {
                self.pads.retain(|p| p.instance_id() != *which);
            }
            Event::ControllerButtonDown { button, .. } => {
                if let Some(b) = pad(*button) {
                    self.down(b, now, out);
                }
            }
            Event::ControllerButtonUp { button, .. } => {
                if let Some(b) = pad(*button) {
                    self.up(b);
                }
            }
            Event::ControllerAxisMotion { axis, value, .. } => {
                let i = match axis {
                    Axis::LeftX => Some(0),
                    Axis::LeftY => Some(1),
                    Axis::RightX => Some(2),
                    Axis::RightY => Some(3),
                    _ => None,
                };
                if let Some(i) = i {
                    self.axes[i] = self.dead(*value);
                }
                let v = self.dead(*value) as f32 / 32767.0;
                let trig = |v: f32| v > 0.5;
                match axis {
                    Axis::TriggerLeft | Axis::TriggerRight => {
                        let b = if *axis == Axis::TriggerLeft {
                            Button::L2
                        } else {
                            Button::R2
                        };
                        let was = self.down & (1 << b as u32) != 0;
                        if trig(v) && !was {
                            self.down(b, now, out);
                        } else if v < 0.3 && was {
                            self.up(b);
                        }
                    }
                    Axis::LeftX | Axis::LeftY if self.stick_nav => {
                        let (neg, pos, ni, pi) = if *axis == Axis::LeftX {
                            (Button::Left, Button::Right, 2, 3)
                        } else {
                            (Button::Up, Button::Down, 0, 1)
                        };
                        for (b, i, on) in [(neg, ni, v < -0.5), (pos, pi, v > 0.5)] {
                            let off = if b == neg { v > -0.3 } else { v < 0.3 };
                            if on && !self.stick[i] {
                                self.stick[i] = true;
                                self.down(b, now, out);
                            } else if off && self.stick[i] {
                                self.stick[i] = false;
                                self.up(b);
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Logs every joystick SDL finds, and gives the RP5's gamepad its layout.
    fn joystick_added(&mut self, i: u32) {
        let name = self.gc.name_for_index(i).unwrap_or_default();
        let guid = self
            .joy
            .as_ref()
            .and_then(|j| j.device_guid(i).ok())
            .map(|g| g.string())
            .unwrap_or_default();
        let known = self.gc.is_game_controller(i);
        eprintln!("ora: joystick {i}: \"{name}\" {guid}, controller: {known}");
        if name == RP5_PAD && !guid.is_empty() {
            match self.gc.add_mapping(&format!("{guid},{RP5_PAD},{RP5_MAP}")) {
                Ok(_) => self.open(i),
                Err(e) => eprintln!("ora: no mapping for the gamepad: {e}"),
            }
        }
    }

    fn open(&mut self, i: u32) {
        match self.gc.open(i) {
            Ok(c) => {
                if !self.pads.iter().any(|p| p.instance_id() == c.instance_id()) {
                    eprintln!("ora: using controller \"{}\"", c.name());
                    self.pads.push(c);
                }
            }
            Err(e) => eprintln!("ora: can't open controller {i}: {e}"),
        }
    }

    /// What a game sees: the buttons held, in libretro's RetroPad layout. The face buttons
    /// keep their positions, so the bottom one (ora's A) is the RetroPad's B. Home is left
    /// out: it opens the Quick menu.
    pub fn retro_pad(&self) -> crate::retro::Pad {
        use crate::retro::joy;
        let map = [
            (Button::Up, joy::UP),
            (Button::Down, joy::DOWN),
            (Button::Left, joy::LEFT),
            (Button::Right, joy::RIGHT),
            (Button::A, joy::B),
            (Button::B, joy::A),
            (Button::X, joy::Y),
            (Button::Y, joy::X),
            (Button::L1, joy::L),
            (Button::R1, joy::R),
            (Button::L2, joy::L2),
            (Button::R2, joy::R2),
            (Button::Start, joy::START),
            (Button::Select, joy::SELECT),
        ];
        let mut buttons = 0;
        for (b, bit) in map {
            if self.down & (1 << b as u32) != 0 {
                buttons |= bit;
            }
        }
        crate::retro::Pad {
            buttons,
            sticks: self.axes,
        }
    }

    /// A stick value with the dead zone taken out, rescaled to the full range.
    fn dead(&self, v: i16) -> i16 {
        let x = v as f32 / 32767.0;
        let dz = self.dead_zone.clamp(0.0, 0.9);
        if x.abs() <= dz {
            return 0;
        }
        let k = (x.abs() - dz) / (1.0 - dz);
        (k.min(1.0) * 32767.0 * x.signum()) as i16
    }

    /// Any button or stick away from rest, so the screen doesn't dim mid-game.
    pub fn active(&self) -> bool {
        self.down != 0 || self.axes.iter().any(|&a| a != 0)
    }

    /// Repeats for a held D-pad: 380 ms, then every 90 ms, every 60 ms after a second.
    /// The power key counts as held after 800 ms.
    pub fn tick(&mut self, now: Instant, out: &mut Vec<Press>) {
        if let Some(t) = self.power {
            if now - t >= POWER_HOLD {
                self.power = None;
                out.push(Press {
                    b: Button::PowerHold,
                    repeat: false,
                });
            }
        }
        if let Some((b, t0, last)) = self.held {
            let held = now - t0;
            if held < FIRST {
                return;
            }
            let step = if held > FAST_AFTER { FAST } else { STEP };
            if last == t0 || now - last >= step {
                out.push(Press { b, repeat: true });
                self.held = Some((b, t0, now));
            }
        }
    }

    /// Runs the motors as hard as the game asks (strong, weak; 0 stops them): through
    /// every controller that can rumble, and every other vibration motor.
    pub fn rumble(&mut self, r: [u16; 2], now: Instant) {
        let (last, at) = self.rumble_sent;
        let renew = r != [0; 2] && at.map_or(true, |t| now - t >= RUMBLE_RENEW);
        if r == last && !renew {
            return;
        }
        self.rumble_sent = (r, Some(now));
        for p in &mut self.pads {
            if p.has_rumble() {
                let _ = p.set_rumble(r[0], r[1], RUMBLE_MS);
            }
        }
        if self.motors.is_none() && r != [0; 2] {
            self.motors = Some(self.open_motors());
        }
        let strength = r[0].max(r[1]) as f32 / 65535.0;
        for m in self.motors.iter().flatten() {
            unsafe {
                if strength > 0.0 {
                    sdl2::sys::SDL_HapticRumblePlay(m.0, strength, RUMBLE_MS);
                } else {
                    sdl2::sys::SDL_HapticRumbleStop(m.0);
                }
            }
        }
    }

    /// Every haptic device that isn't one of the controllers already rumbling.
    fn open_motors(&self) -> Vec<Motor> {
        use sdl2::sys::*;
        let mut out = Vec::new();
        if self.haptic.is_none() {
            return out;
        }
        let pads: Vec<String> = self.pads.iter().map(|p| p.name()).collect();
        for i in 0..unsafe { SDL_NumHaptics() } {
            let name = unsafe {
                let n = SDL_HapticName(i);
                if n.is_null() {
                    String::new()
                } else {
                    std::ffi::CStr::from_ptr(n).to_string_lossy().into_owned()
                }
            };
            if pads.contains(&name) {
                continue;
            }
            let h = unsafe { SDL_HapticOpen(i) };
            if h.is_null() {
                continue;
            }
            let m = Motor(h);
            if unsafe { SDL_HapticRumbleSupported(h) } == 1 && unsafe { SDL_HapticRumbleInit(h) } == 0
            {
                eprintln!("ora: vibration motor \"{name}\"");
                out.push(m);
            }
        }
        out
    }

    pub fn repeating(&self) -> bool {
        matches!(self.held, Some((_, t0, last)) if last != t0)
    }

    /// How long until the next repeat could fire, or the power key count as held.
    pub fn next_wake(&self, now: Instant) -> Option<Duration> {
        if let Some(t) = self.power {
            return Some(POWER_HOLD.saturating_sub(now - t));
        }
        self.held.map(|(_, t0, last)| {
            let held = now - t0;
            if held < FIRST {
                FIRST - held
            } else {
                let step = if held > FAST_AFTER { FAST } else { STEP };
                step.saturating_sub(now - last)
            }
        })
    }
}
