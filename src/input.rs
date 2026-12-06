//! The handheld's buttons, from a keyboard or any game controller.
//!
//! Keyboard: arrows = D-pad, Z = A, X = B, A = X, S = Y, Q / W = L1 / R1, 1 / 2 = L2 / R2,
//! Enter = Start, Right Shift = Select, Esc = Home.

use sdl2::controller::{Axis, Button as Pad, GameController};
use sdl2::event::Event;
use sdl2::keyboard::Keycode;
use sdl2::GameControllerSubsystem;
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
}

impl Button {
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Button::Up | Button::Down | Button::Left | Button::Right | Button::L2 | Button::R2
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Press {
    pub b: Button,
    pub repeat: bool,
}

const FIRST: Duration = Duration::from_millis(380);
const STEP: Duration = Duration::from_millis(90);
const FAST: Duration = Duration::from_millis(60);
const FAST_AFTER: Duration = Duration::from_millis(1000);

pub struct Input {
    gc: GameControllerSubsystem,
    pads: Vec<GameController>,
    held: Option<(Button, Instant, Instant)>,
    /// Stick directions currently pushed, so they act like D-pad presses.
    stick: [bool; 4],
    /// Every button held right now, as bits of `Button as u16`.
    down: u16,
    /// Left stick x, y, right stick x, y.
    axes: [i16; 4],
}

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
        Input {
            gc,
            pads: Vec::new(),
            held: None,
            stick: [false; 4],
            down: 0,
            axes: [0; 4],
        }
    }

    fn down(&mut self, b: Button, now: Instant, out: &mut Vec<Press>) {
        self.down |= 1 << b as u16;
        out.push(Press { b, repeat: false });
        if b.repeats() {
            self.held = Some((b, now, now));
        }
    }

    fn up(&mut self, b: Button) {
        self.down &= !(1 << b as u16);
        if matches!(self.held, Some((h, _, _)) if h == b) {
            self.held = None;
        }
    }

    pub fn event(&mut self, e: &Event, now: Instant, out: &mut Vec<Press>) {
        match e {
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
            Event::ControllerDeviceAdded { which, .. } => {
                if let Ok(c) = self.gc.open(*which) {
                    self.pads.push(c);
                }
            }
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
                let v = *value as f32 / 32767.0;
                let i = match axis {
                    Axis::LeftX => Some(0),
                    Axis::LeftY => Some(1),
                    Axis::RightX => Some(2),
                    Axis::RightY => Some(3),
                    _ => None,
                };
                if let Some(i) = i {
                    self.axes[i] = *value;
                }
                let trig = |v: f32| v > 0.5;
                match axis {
                    Axis::TriggerLeft | Axis::TriggerRight => {
                        let b = if *axis == Axis::TriggerLeft {
                            Button::L2
                        } else {
                            Button::R2
                        };
                        let was = self.down & (1 << b as u16) != 0;
                        if trig(v) && !was {
                            self.down(b, now, out);
                        } else if v < 0.3 && was {
                            self.up(b);
                        }
                    }
                    Axis::LeftX | Axis::LeftY => {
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
            if self.down & (1 << b as u16) != 0 {
                buttons |= bit;
            }
        }
        crate::retro::Pad {
            buttons,
            sticks: self.axes,
        }
    }

    /// Repeats for a held D-pad: 380 ms, then every 90 ms, every 60 ms after a second.
    pub fn tick(&mut self, now: Instant, out: &mut Vec<Press>) {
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

    pub fn repeating(&self) -> bool {
        matches!(self.held, Some((_, t0, last)) if last != t0)
    }

    /// How long until the next repeat could fire.
    pub fn next_wake(&self, now: Instant) -> Option<Duration> {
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
