//! The Add games sheet: a QR code and the address of the page that sends games to ora
//! (see `share.rs`), and what is arriving. The page is served only while this is open;
//! closing it rescans the library if anything came in.

use super::overlay::Overlay;
use super::App;
use crate::art::Icon;
use crate::gfx::{black, white, RR, W};
use crate::input::{Button, Press};
use crate::share::{Progress, Share, Target};
use crate::text::{self, Style};

const TOP: f32 = 300.0;
const X0: f32 = 346.0;
/// The QR code's white plate.
const PLATE: f32 = 420.0;
const URL: Style = Style {
    size: 56.0,
    line: 64.0,
    weight: 800,
    track: -0.5,
};

pub struct AddGames {
    server: Option<Share>,
    url: String,
    /// The QR code's modules, row by row, and its width in modules.
    qr: Vec<bool>,
    n: usize,
    last: Progress,
}

impl App {
    pub(super) fn add_games_open(&mut self) {
        let Some(ip) = self.net.ip.clone().filter(|_| self.net.connected.is_some()) else {
            self.toast("Connect to Wi-Fi first");
            self.settings_open_tab(super::From::Home, "Wi-Fi");
            return;
        };
        let Some(games) = self.m.games_dir.clone() else {
            self.toast("There's no games folder");
            return;
        };
        let mut targets: Vec<Target> = self
            .m
            .consoles
            .iter()
            .map(|c| Target {
                id: c.id.to_string(),
                name: c.name.to_string(),
                dir: games.join(c.id),
            })
            .collect();
        targets.push(Target {
            id: "bios".to_string(),
            name: "BIOS files".to_string(),
            dir: self.emu.system.clone(),
        });
        let server = match Share::start(targets) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("ora: add games: can't serve: {e}");
                self.toast("Couldn't start sharing");
                return;
            }
        };
        let url = server.url(&ip);
        let (qr, n) = match qrcodegen::QrCode::encode_text(&url, qrcodegen::QrCodeEcc::Medium) {
            Ok(q) => {
                let n = q.size() as usize;
                let mods = (0..n * n)
                    .map(|i| q.get_module((i % n) as i32, (i / n) as i32))
                    .collect();
                (mods, n)
            }
            Err(_) => (Vec::new(), 0),
        };
        self.overlay_show(Overlay::AddGames(AddGames {
            server: Some(server),
            url,
            qr,
            n,
            last: Progress::default(),
        }));
    }

    pub(super) fn add_games_press(&mut self, p: Press) {
        if matches!(p.b, Button::B | Button::Home | Button::A) && !p.repeat {
            self.add_games_close();
        }
    }

    /// Stops serving, and rescans if games came in.
    fn add_games_close(&mut self) {
        let done = match &mut self.ov {
            Some(Overlay::AddGames(a)) => {
                let p = a.server.as_ref().map(|s| s.progress()).unwrap_or_default();
                a.last = p.clone();
                a.server = None;
                p.done
            }
            _ => 0,
        };
        self.overlay_close();
        if done == 0 {
            return;
        }
        if self.play.game.is_some() {
            self.toast("Quit the game to see the new games");
            return;
        }
        self.library_reload();
        self.toast(&match done {
            1 => "Added 1 file".to_string(),
            n => format!("Added {n} files"),
        });
    }

    pub(super) fn add_games_update(&mut self) {
        if let Some(Overlay::AddGames(a)) = &mut self.ov {
            if let Some(s) = &a.server {
                a.last = s.progress();
            }
        }
        self.lifts.focus(None);
        self.ring_target = None;
    }

    pub(super) fn add_games_step(&self) -> bool {
        matches!(&self.ov, Some(Overlay::AddGames(a)) if a.last.current.is_some())
    }

    pub(super) fn add_games_draw(&mut self, a: &AddGames, rise: f32) {
        let top = TOP + rise;
        self.sheet(RR::new(-2.0, top, W + 4.0, 1080.0 - TOP + 80.0, 40.0));

        // The QR code, dark on a white plate so every phone camera reads it.
        let plate = RR::new(X0, top + 64.0, PLATE, PLATE, 32.0);
        if a.n > 0 {
            self.g.fill_rr(plate, white(1.0));
            let quiet = 3.0;
            let m = ((PLATE - 2.0 * 24.0) / (a.n as f32 + 2.0 * quiet)).floor();
            let side = m * a.n as f32;
            let (x0, y0) = (
                (plate.x + (PLATE - side) / 2.0).round(),
                (plate.y + (PLATE - side) / 2.0).round(),
            );
            for y in 0..a.n {
                let mut x = 0;
                while x < a.n {
                    if !a.qr[y * a.n + x] {
                        x += 1;
                        continue;
                    }
                    let start = x;
                    while x < a.n && a.qr[y * a.n + x] {
                        x += 1;
                    }
                    let r = RR::new(
                        x0 + start as f32 * m,
                        y0 + y as f32 * m,
                        (x - start) as f32 * m,
                        m,
                        0.0,
                    );
                    self.g.fill_rr(r, black(1.0));
                }
            }
        }

        let tx = X0 + PLATE + 72.0;
        self.icon(Icon::Wifi, tx, top + 64.0 + 6.0, 36.0, white(1.0));
        self.t.draw(
            &mut self.g,
            "Add games",
            text::TITLE_S,
            tx + 36.0 + 16.0,
            top + 64.0,
            white(1.0),
        );
        self.t
            .draw(&mut self.g, &a.url, URL, tx, top + 64.0 + 96.0, white(1.0));
        self.t.draw(
            &mut self.g,
            "On a phone or computer on the same Wi-Fi",
            text::BODY,
            tx,
            top + 64.0 + 96.0 + 76.0,
            white(0.6),
        );

        // What is arriving, and what came in.
        let y = top + 64.0 + PLATE - 120.0;
        let p = &a.last;
        match &p.current {
            Some((name, got, len)) => {
                let frac = if *len > 0 {
                    *got as f32 / *len as f32
                } else {
                    0.0
                };
                let w = 1574.0 - tx;
                let pct = format!("{}%", (frac * 100.0).floor() as u32);
                let pw = self.t.measure(&pct, text::META);
                let name = self.t.ellipsize(name, text::LABEL, w - pw - 24.0);
                self.t
                    .draw(&mut self.g, &name, text::LABEL, tx, y, white(1.0));
                self.t
                    .draw_right(&mut self.g, &pct, text::META, tx + w, y, white(0.72));
                let track = RR::new(tx, y + 64.0, w, 16.0, 8.0);
                self.g.fill_rr(track, white(0.14));
                self.g.bar_fill(track, frac, white(1.0));
            }
            None => {
                let s = match (p.done, p.failed) {
                    (0, 0) => "Waiting for files".to_string(),
                    (d, 0) => files_text(d, "added"),
                    (0, f) => files_text(f, "didn't arrive"),
                    (d, f) => format!("{}, {} didn't arrive", files_text(d, "added"), f),
                };
                self.t
                    .draw(&mut self.g, &s, text::LABEL, tx, y, white(0.72));
            }
        }
        self.hints(&[("B", "Done")]);
    }
}

fn files_text(n: u32, what: &str) -> String {
    match n {
        1 => format!("1 file {what}"),
        n => format!("{n} files {what}"),
    }
}
