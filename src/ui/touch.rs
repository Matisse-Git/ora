//! The touchscreen, as a second way to do what the buttons do.
//!
//! A tap focuses what is under the finger; a tap on what already has the focus does what A
//! does (keys on the keyboard type at once). A drag moves the focus a step for every
//! `STEP` pixels, the way the content would follow the finger, so lists and rows scroll as
//! they do with the D-pad. A swipe in from the left edge goes back, like B. Touches do
//! nothing while a game is playing.

use super::{App, Screen};
use crate::input::{Button, Press};

/// How far a finger moves before a touch is a drag, not a tap.
const SLOP: f32 = 28.0;
/// Drag distance per focus step.
const STEP: f32 = 150.0;
/// Swipes starting this close to the left edge go back.
const EDGE: f32 = 56.0;
const BACK: f32 = 220.0;

/// A finger, in the 1920×1080 frame.
#[derive(Clone, Copy, Debug)]
pub enum TouchEv {
    Down(i64, f32, f32),
    Move(i64, f32, f32),
    Up(i64, f32, f32),
}

#[derive(Default)]
pub struct Touch {
    /// The finger being followed (others are ignored), and where it went down.
    finger: Option<(i64, f32, f32)>,
    /// Some(true) once it is a horizontal drag, Some(false) a vertical one.
    axis: Option<bool>,
    steps: i32,
}

/// Where a touch lands in the 1920×1080 frame: the panel reports 0 to 1 across itself, and
/// the frame is shown turned `rotate` degrees clockwise.
pub fn to_frame(nx: f32, ny: f32, rotate: u32) -> (f32, f32) {
    let (u, v) = match rotate % 360 {
        90 => (ny, 1.0 - nx),
        180 => (1.0 - nx, 1.0 - ny),
        270 => (1.0 - ny, nx),
        _ => (nx, ny),
    };
    (u * crate::gfx::W, v * crate::gfx::H)
}

impl App {
    pub fn touch(&mut self, ev: TouchEv) {
        let in_game = self.screen == Screen::Game && !self.ov_open;
        if in_game || self.splash.is_some() {
            return;
        }
        match ev {
            TouchEv::Down(id, x, y) => {
                if self.touch.finger.is_none() {
                    self.touch = Touch {
                        finger: Some((id, x, y)),
                        ..Touch::default()
                    };
                }
            }
            TouchEv::Move(id, x, y) => {
                let Some((f, sx, sy)) = self.touch.finger else {
                    return;
                };
                if f != id {
                    return;
                }
                let (dx, dy) = (x - sx, y - sy);
                if self.touch.axis.is_none() && dx.hypot(dy) > SLOP {
                    self.touch.axis = Some(dx.abs() > dy.abs());
                    self.activity();
                }
                let Some(horizontal) = self.touch.axis else {
                    return;
                };
                if horizontal && sx < EDGE && dx > 0.0 {
                    return; // going back, on release
                }
                let d = if horizontal { dx } else { dy };
                let n = (d / STEP) as i32;
                while self.touch.steps != n {
                    // The content follows the finger: dragging left brings what's right.
                    let b = match (horizontal, n > self.touch.steps) {
                        (true, true) => Button::Left,
                        (true, false) => Button::Right,
                        (false, true) => Button::Up,
                        (false, false) => Button::Down,
                    };
                    self.touch.steps += if n > self.touch.steps { 1 } else { -1 };
                    self.press(Press { b, repeat: false });
                }
            }
            TouchEv::Up(id, x, y) => {
                let Some((f, sx, _)) = self.touch.finger else {
                    return;
                };
                if f != id {
                    return;
                }
                match self.touch.axis {
                    None => self.touch_tap(x, y),
                    Some(true) if sx < EDGE && x - sx > BACK => {
                        self.press(Press {
                            b: Button::B,
                            repeat: false,
                        });
                    }
                    _ => {}
                }
                self.touch = Touch::default();
            }
        }
    }

    fn touch_tap(&mut self, x: f32, y: f32) {
        // A dimmed or sleeping screen only wakes, as with a button.
        if self.dimmed || self.sleeping {
            self.press(Press {
                b: Button::Up,
                repeat: false,
            });
            return;
        }
        self.activity();
        let hit = if self.ov_open {
            self.overlay_tap(x, y)
        } else {
            match self.screen {
                Screen::Home => self.home_tap(x, y),
                Screen::Library => self.lib_tap(x, y),
                Screen::Detail => self.detail_tap(x, y),
                Screen::Settings => self.settings_tap(x, y),
                Screen::Quick => self.quick_tap(x, y),
                Screen::Files => self.files_tap(x, y),
                Screen::Game => None,
            }
        };
        if hit == Some(true) {
            self.press(Press {
                b: Button::A,
                repeat: false,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_with_the_frame() {
        assert_eq!(to_frame(0.25, 0.5, 0), (480.0, 540.0));
        // Turned 270°: the panel's top-left corner is the frame's top-right.
        assert_eq!(to_frame(0.0, 0.0, 270), (1920.0, 0.0));
        assert_eq!(to_frame(1.0, 1.0, 270), (0.0, 1080.0));
        assert_eq!(to_frame(0.0, 1.0, 270), (0.0, 0.0));
    }
}
