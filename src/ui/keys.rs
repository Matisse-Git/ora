//! The keyboard sheet: a frosted sheet with a field and an on-screen keyboard, for a
//! network's password or the name of a hidden network, and for the ScreenScraper account.
//!
//! A types, B deletes (on an empty field it closes), X cycles abc, ABC and 123,
//! Y shows the password, Start joins.

use super::overlay::Overlay;
use super::App;
use crate::wifi::{Cmd, Failed};
use crate::art::Icon;
use crate::gfx::{black, hex, white, RR, W};
use crate::input::{Button, Press};
use crate::text::{self, Style};
use std::time::{Duration, Instant};

pub const SHEET_Y: f32 = 300.0;
const X0: f32 = 346.0;
const FIELD_W: f32 = 1228.0;
const KEY_W: f32 = 112.0;
const KEY_H: f32 = 84.0;
const KEY_GAP: f32 = 12.0;
const KEY: Style = Style {
    size: 36.0,
    line: 44.0,
    weight: 600,
    track: 0.0,
};
const KEY_BOLD: Style = Style {
    size: 30.0,
    line: 40.0,
    weight: 800,
    track: 0.0,
};
const NAME: Style = Style {
    size: 40.0,
    line: 48.0,
    weight: 800,
    track: 0.0,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Key {
    Char(char),
    Shift,
    Delete,
    Mode,
    Space,
    Join,
}

/// What the field is for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Field {
    /// The password of this network.
    Password(String),
    /// The name of a hidden network; its password comes next.
    Name,
    /// A ScreenScraper username; its password comes next.
    SsUser,
    SsPassword(String),
    /// A ScreenScraper developer id; its password comes next.
    DevId,
    DevPassword(String),
    /// A new name for this file or folder.
    Rename(std::path::PathBuf),
    /// A folder to make in this one.
    NewFolder(std::path::PathBuf),
}

impl Field {
    /// Shown as typed, not as dots.
    fn plain(&self) -> bool {
        matches!(
            self,
            Field::Name | Field::SsUser | Field::DevId | Field::Rename(_) | Field::NewFolder(_)
        )
    }

    /// What Start and the big key say.
    fn go(&self) -> &'static str {
        match self {
            Field::Name | Field::SsUser | Field::DevId => "Next",
            Field::Password(_) => "Join",
            Field::SsPassword(_) | Field::DevPassword(_) => "Save",
            Field::Rename(_) => "Rename",
            Field::NewFolder(_) => "Create",
        }
    }
}

pub struct Keys {
    field: Field,
    /// The join was seen under way, so a failure now is this join's.
    under_way: bool,
    text: String,
    /// 0 abc, 1 ABC, 2 123.
    mode: usize,
    row: usize,
    col: usize,
    show: bool,
    typed_at: Option<Instant>,
    joining: Option<Instant>,
    wrong: bool,
}

const ROWS: [[&str; 3]; 3] = [
    ["qwertyuiop", "asdfghjkl", "zxcvbnm"],
    ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"],
    ["1234567890", "-/:;()&@\"", ".,?!'#%"],
];

impl Keys {
    fn rows(&self) -> Vec<Vec<(Key, f32)>> {
        let chars = ROWS[self.mode];
        let row = |s: &str| -> Vec<(Key, f32)> { s.chars().map(|c| (Key::Char(c), KEY_W)).collect() };
        let mut third = vec![(Key::Shift, 174.0)];
        third.extend(row(chars[2]));
        third.push((Key::Delete, 174.0));
        vec![
            row(chars[0]),
            row(chars[1]),
            third,
            vec![(Key::Mode, 236.0), (Key::Space, 732.0), (Key::Join, 236.0)],
        ]
    }

    /// Each key's rect, by row, for a sheet whose top is `top`.
    fn rects(&self, top: f32) -> Vec<Vec<(Key, RR)>> {
        self.rows()
            .into_iter()
            .enumerate()
            .map(|(r, keys)| {
                let mut x = X0 + if r == 1 { 62.0 } else { 0.0 };
                let y = top + 248.0 + r as f32 * (KEY_H + KEY_GAP);
                keys.into_iter()
                    .map(|(k, w)| {
                        let rr = RR::new(x, y, w, KEY_H, 20.0);
                        x += w + KEY_GAP;
                        (k, rr)
                    })
                    .collect()
            })
            .collect()
    }
}

impl App {
    pub(super) fn keys_open(&mut self, field: Field) {
        self.keys_open_with(field, String::new());
    }

    /// Opens the keyboard with `text` already in the field.
    pub(super) fn keys_open_with(&mut self, field: Field, text: String) {
        let name = field.plain();
        self.overlay_show(Overlay::Keys(Keys {
            field,
            under_way: false,
            text,
            mode: 0,
            // Opens on g.
            row: 1,
            col: 4,
            show: name,
            typed_at: None,
            joining: None,
            wrong: false,
        }));
    }

    fn keys(&mut self) -> Option<&mut Keys> {
        match &mut self.ov {
            Some(Overlay::Keys(k)) => Some(k),
            _ => None,
        }
    }

    pub(super) fn keys_press(&mut self, p: Press) {
        let now = self.now;
        let Some(k) = self.keys() else {
            return;
        };
        if k.joining.is_some() {
            return;
        }
        let rects = k.rects(SHEET_Y);
        let (row, col) = (k.row, k.col);
        match p.b {
            Button::Left | Button::Right => {
                let n = rects[row].len();
                let next = if p.b == Button::Left {
                    col.checked_sub(1)
                } else {
                    Some(col + 1).filter(|&c| c < n)
                };
                match next {
                    Some(c) => k.col = c,
                    None => {
                        if !p.repeat {
                            self.bump(p.b)
                        }
                    }
                }
            }
            Button::Up | Button::Down => {
                let next = if p.b == Button::Up {
                    row.checked_sub(1)
                } else {
                    Some(row + 1).filter(|&r| r < rects.len())
                };
                match next {
                    Some(r) => {
                        // The key in the next row nearest in x.
                        let cx = rects[row][col].1.cx();
                        let c = (0..rects[r].len())
                            .min_by(|&a, &b| {
                                (rects[r][a].1.cx() - cx)
                                    .abs()
                                    .total_cmp(&(rects[r][b].1.cx() - cx).abs())
                            })
                            .unwrap_or(0);
                        k.row = r;
                        k.col = c;
                    }
                    None => {
                        if !p.repeat {
                            self.bump(p.b)
                        }
                    }
                }
            }
            Button::A => {
                let key = rects[row][col].0;
                match key {
                    Key::Char(c) => {
                        if k.text.chars().count() < 63 {
                            k.text.push(c);
                            k.typed_at = Some(now);
                            k.wrong = false;
                            // A capital is one letter; back to lowercase after it.
                            if k.mode == 1 {
                                k.mode = 0;
                            }
                        }
                    }
                    Key::Space if !p.repeat => {
                        k.text.push(' ');
                        k.typed_at = Some(now);
                    }
                    Key::Shift if !p.repeat => k.mode = if k.mode == 1 { 0 } else { 1 },
                    Key::Mode if !p.repeat => k.mode = if k.mode == 2 { 0 } else { 2 },
                    Key::Delete => {
                        k.text.pop();
                    }
                    Key::Join if !p.repeat => self.keys_join(),
                    _ => {}
                }
            }
            Button::B => {
                if k.text.is_empty() {
                    if !p.repeat {
                        self.overlay_close();
                    }
                } else {
                    k.text.pop();
                    k.wrong = false;
                }
            }
            Button::X if !p.repeat => k.mode = (k.mode + 1) % 3,
            Button::Y if !p.repeat => k.show = !k.show,
            Button::Start if !p.repeat => self.keys_join(),
            Button::Home if !p.repeat => self.overlay_close(),
            _ => {}
        }
    }

    /// Start or the Join key: a name moves on to its password; a password joins.
    fn keys_join(&mut self) {
        let now = self.now;
        let Some(k) = self.keys() else {
            return;
        };
        let text = k.text.clone();
        match k.field.clone() {
            Field::Name => {
                if text.trim().is_empty() {
                    self.bump_x.kick(-900.0);
                    return;
                }
                self.ov = None;
                self.keys_open(Field::Password(text));
            }
            Field::SsUser => {
                if text.trim().is_empty() {
                    self.bump_x.kick(-900.0);
                    return;
                }
                let pass = self.clips_saved().password;
                self.ov = None;
                self.keys_open_with(Field::SsPassword(text.trim().to_string()), pass);
            }
            Field::DevId => {
                if text.trim().is_empty() {
                    self.bump_x.kick(-900.0);
                    return;
                }
                let pass = self.clips_saved().devpassword;
                self.ov = None;
                self.keys_open_with(Field::DevPassword(text.trim().to_string()), pass);
            }
            Field::SsPassword(user) => {
                self.overlay_close();
                self.clips_save(|a| {
                    a.user = user.clone();
                    a.password = text.clone();
                });
            }
            Field::DevPassword(id) => {
                self.overlay_close();
                self.clips_save(|a| {
                    a.devid = id.clone();
                    a.devpassword = text.clone();
                });
            }
            Field::Rename(p) => {
                if !crate::files::name_ok(&text) {
                    self.bump_x.kick(-900.0);
                    return;
                }
                self.overlay_close();
                self.files_rename(p, text);
            }
            Field::NewFolder(d) => {
                if !crate::files::name_ok(&text) {
                    self.bump_x.kick(-900.0);
                    return;
                }
                self.overlay_close();
                self.files_new_folder(d, text);
            }
            Field::Password(ssid) => {
                k.joining = Some(now);
                k.under_way = false;
                k.wrong = false;
                let psk = (!text.is_empty()).then_some(text);
                self.wifi.send(Cmd::Join { ssid, psk });
            }
        }
    }

    pub(super) fn keys_update(&mut self) {
        let now = self.now;
        let net = self.net.clone();
        let Some(k) = self.keys() else {
            return;
        };
        // Joining: wait for the Wi-Fi thread to take it up, then to finish.
        let mut joined = None;
        if let (Some(t), Field::Password(ssid)) = (k.joining, &k.field) {
            if net.joining.as_deref() == Some(ssid) {
                k.under_way = true;
            }
            let failed = net.failed.as_ref().is_some_and(|(s, _)| s == ssid);
            if net.connected.as_deref() == Some(ssid) {
                joined = Some(ssid.clone());
            } else if (k.under_way && net.joining.is_none() && failed)
                || now - t > Duration::from_secs(40)
            {
                let why = net.failed.as_ref().map(|f| f.1.clone());
                k.joining = None;
                k.wrong = why != Some(Failed::NoAnswer);
                self.bump_x.kick(-900.0);
                if why == Some(Failed::NoAnswer) {
                    self.toast("The network didn’t answer");
                }
            }
        }
        if let Some(n) = joined {
            self.overlay_close();
            self.toast(&format!("Connected to {n}"));
            return;
        }
        let Some(k) = self.keys() else {
            return;
        };
        let rects = k.rects(SHEET_Y);
        let (row, col) = (k.row.min(rects.len() - 1), k.col);
        let col = col.min(rects[row].len() - 1);
        k.row = row;
        k.col = col;
        self.lifts.focus(Some(50_000 + (row * 16 + col) as u32));
        self.ring_target = Some(rects[row][col].1.scaled(1.05));
    }

    /// A tap on a key presses it at once.
    pub(super) fn keys_tap(&mut self, x: f32, y: f32) -> Option<bool> {
        let k = self.keys()?;
        let rects = k.rects(SHEET_Y);
        for (row, keys) in rects.iter().enumerate() {
            if let Some(col) = keys.iter().position(|(_, r)| r.contains(x, y)) {
                k.row = row;
                k.col = col;
                return Some(true);
            }
        }
        None
    }

    pub(super) fn keys_step(&mut self) -> bool {
        let now = self.now;
        match self.keys() {
            Some(k) => {
                k.joining.is_some() || k.typed_at.is_some_and(|t| now - t < Duration::from_millis(1100))
            }
            None => false,
        }
    }

    pub(super) fn keys_draw(&mut self, k: &Keys, rise: f32) {
        let now = self.now;
        let top = SHEET_Y + rise;
        self.sheet(RR::new(-2.0, top, W + 4.0, 1080.0 - SHEET_Y + 80.0, 40.0));

        let name = match &k.field {
            Field::Password(ssid) => ssid.as_str(),
            Field::Name => "Network name",
            Field::SsUser => "ScreenScraper username",
            Field::DevId => "Developer id",
            Field::SsPassword(_) | Field::DevPassword(_) => "Password",
            Field::Rename(_) => "Rename",
            Field::NewFolder(_) => "New folder",
        };
        let icon = match &k.field {
            Field::Password(_) | Field::Name => Icon::Wifi,
            Field::Rename(_) => Icon::Pencil,
            Field::NewFolder(_) => Icon::FolderAdd,
            _ => Icon::Lock,
        };
        self.icon(icon, X0 + 6.0, top + 44.0 + 6.0, 36.0, white(1.0));
        self.t
            .draw(&mut self.g, name, NAME, X0 + 6.0 + 36.0 + 16.0, top + 44.0, white(1.0));

        // The field: dots, with the newest letter shown for a second.
        let mut field = RR::new(X0, top + 124.0, FIELD_W, 84.0, 24.0);
        if k.wrong {
            field = field.moved(self.bump_x.x, 0.0);
        }
        self.g.fill_rr(field, black(0.4));
        let edge = if k.wrong { hex(0xFF6A5C, 0.8) } else { white(0.12) };
        self.g.stroke_rr(field, -1.5, 0.0, &|_, _| edge);
        let mut x = field.x + 32.0;
        let cy = field.cy();
        let n = k.text.chars().count();
        let recent = k.typed_at.is_some_and(|t| now - t < Duration::from_secs(1));
        if k.show {
            x += self.t.draw(&mut self.g, &k.text, KEY, x, cy - 22.0, white(1.0));
        } else {
            for (i, c) in k.text.chars().enumerate() {
                if i + 1 == n && recent {
                    x += self
                        .t
                        .draw(&mut self.g, &c.to_string(), KEY, x, cy - 22.0, white(1.0))
                        + 3.0;
                } else {
                    self.g
                        .fill_rr(RR::new(x + 3.0, cy - 7.0, 14.0, 14.0, 7.0), white(1.0));
                    x += 23.0;
                }
            }
        }
        if k.joining.is_none() {
            self.g
                .fill_rr(RR::new(x + 4.0, cy - 20.0, 3.0, 40.0, 1.0), white(1.0));
        }
        let eye = RR::new(field.x + field.w - 20.0 - 56.0, cy - 28.0, 56.0, 56.0, 28.0);
        if k.joining.is_some() {
            let s = self.secs();
            self.spinner(eye.cx(), eye.cy(), 18.0, 5.0, s);
        } else {
            self.g.fill_rr(eye, white(if k.show { 0.3 } else { 0.12 }));
            self.icon(Icon::Eye, eye.x + 12.0, eye.y + 12.0, 32.0, white(1.0));
        }
        if k.wrong {
            self.t.draw(
                &mut self.g,
                "Wrong password",
                text::CAPTION,
                field.x + 32.0,
                field.y + field.h + 4.0,
                hex(0xFF6A5C, 1.0),
            );
        }

        // Keys.
        let rects = k.rects(top);
        for (r, row) in rects.iter().enumerate() {
            for (c, (key, rr)) in row.iter().enumerate() {
                let on = r == k.row && c == k.col;
                let lift = 1.0 + 0.05 * self.lifts.get(50_000 + (r * 16 + c) as u32);
                let mut rr = rr.scaled(lift);
                if on {
                    rr = rr.moved(self.bump_x.x, self.bump_y.x);
                }
                let (bg, fg) = match key {
                    Key::Join => (white(1.0), black(1.0)),
                    Key::Shift | Key::Delete | Key::Mode | Key::Space => {
                        (white(if on { 0.28 } else { 0.06 }), white(1.0))
                    }
                    _ => (white(if on { 0.28 } else { 0.10 }), white(1.0)),
                };
                let shift_on = *key == Key::Shift && k.mode == 1;
                self.g
                    .fill_rr(rr, if shift_on { white(0.4) } else { bg });
                if *key != Key::Join {
                    let t0 = rr.y;
                    self.g.stroke_rr(rr, -1.5, 0.0, &|_, y| {
                        white(if y < t0 + 8.0 { 0.14 } else { 0.0 })
                    });
                }
                let cy = rr.cy();
                match key {
                    Key::Char(ch) => self.t.draw_center(
                        &mut self.g,
                        &ch.to_string(),
                        KEY,
                        rr.cx(),
                        cy - 22.0,
                        fg,
                    ),
                    Key::Shift => self.icon(Icon::Shift, rr.cx() - 18.0, cy - 18.0, 36.0, fg),
                    Key::Delete => self.icon(Icon::Delete, rr.cx() - 18.0, cy - 18.0, 36.0, fg),
                    Key::Mode => self.t.draw_center(
                        &mut self.g,
                        if k.mode == 2 { "abc" } else { "123" },
                        KEY_BOLD,
                        rr.cx(),
                        cy - 20.0,
                        fg,
                    ),
                    Key::Join => self.t.draw_center(
                        &mut self.g,
                        k.field.go(),
                        KEY_BOLD,
                        rr.cx(),
                        cy - 20.0,
                        fg,
                    ),
                    Key::Space => {}
                }
            }
        }
        self.draw_ring_now();
        self.hints(&[("START", k.field.go()), ("B", "Delete"), ("A", "Type")]);
    }
}
