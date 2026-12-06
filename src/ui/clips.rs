//! Fetching gameplay clips (see `clips.rs`): after box art, once online, or from Settings ›
//! Storage. Needs a ScreenScraper account in `screenscraper.txt`.

use super::cards::{Card, Id, Kind};
use super::App;
use crate::clips::{Account, Fetcher, Wanted};

pub struct Clips {
    fetcher: Option<Fetcher>,
    /// Started from Settings, so it says how it went.
    asked: bool,
    /// Asked about once since starting, automatically.
    tried: bool,
    /// Games with a clip, counted when the card was last shown.
    have: Option<usize>,
    /// Whether `screenscraper.txt` has an account, and when it was last read.
    ready: Option<(bool, std::time::Instant)>,
    /// When the account cards were last filled in.
    shown: Option<std::time::Instant>,
}

impl Clips {
    pub fn new() -> Clips {
        Clips {
            fetcher: None,
            asked: false,
            tried: false,
            have: None,
            ready: None,
            shown: None,
        }
    }
}

impl App {
    fn clips_account(&self) -> Option<Account> {
        Account::load(&self.m.system_dir()?)
    }

    /// What `screenscraper.txt` holds now, set up or not.
    pub(super) fn clips_saved(&self) -> Account {
        self.m
            .system_dir()
            .map(|d| Account::read(&d))
            .unwrap_or_default()
    }

    /// Changes the saved account, then fetches if it is now set up.
    pub(super) fn clips_save(&mut self, change: impl Fn(&mut Account)) {
        let Some(dir) = self.m.system_dir() else {
            self.toast("No games folder");
            return;
        };
        let mut a = Account::read(&dir);
        change(&mut a);
        if a.save(&dir).is_err() {
            self.toast("Couldn't save");
            return;
        }
        self.clips.ready = None;
        self.clips.shown = None;
        self.toast("Saved");
        if self.clips_ready() && self.online() {
            self.clips_start(true);
        }
    }

    /// Edits the account (`dev`: the developer id) with the keyboard.
    pub(super) fn clips_edit(&mut self, dev: bool) {
        let a = self.clips_saved();
        if dev {
            self.keys_open_with(super::keys::Field::DevId, a.devid);
        } else {
            self.keys_open_with(super::keys::Field::SsUser, a.user);
        }
    }

    /// Fetches clips for every game without one. `asked`: from Settings, so it also tries
    /// games that had none last time, and says how it went.
    pub(super) fn clips_start(&mut self, asked: bool) {
        if self.clips.fetcher.is_some() {
            return;
        }
        let Some(account) = self.clips_account() else {
            if asked {
                self.toast("Add a developer id first");
            }
            return;
        };
        if !self.online() {
            if asked {
                self.toast("Connect to Wi-Fi first");
            }
            return;
        }
        let wanted: Vec<Wanted> = (0..self.m.games.len())
            .filter_map(|g| {
                let dest = self.m.clip_file(g).filter(|p| !p.is_file())?;
                Some(Wanted {
                    console: self.m.consoles[self.m.games[g].console].id,
                    rom: self.m.games[g].path.clone()?,
                    dest,
                })
            })
            .collect();
        if wanted.is_empty() {
            if asked {
                self.toast("Every game has a video");
            }
            return;
        }
        self.clips.tried = true;
        self.clips.asked = asked;
        self.clips.have = None;
        self.clips.fetcher = Some(Fetcher::start(account, wanted, asked));
    }

    /// Whether there is an account, read again every few seconds. Also writes the empty
    /// `screenscraper.txt` the first time, to be filled in.
    fn clips_ready(&mut self) -> bool {
        match self.clips.ready {
            Some((r, at)) if self.now - at < std::time::Duration::from_secs(5) => r,
            _ => {
                let r = self.clips_account().is_some();
                self.clips.ready = Some((r, self.now));
                r
            }
        }
    }

    /// Starts fetching once box art is done, and says how it went when asked to.
    pub(super) fn clips_update(&mut self) {
        if self.clips.ready.is_none() {
            self.clips_ready();
        }
        if !self.clips.tried && self.covers_settled() && self.splash.is_none() {
            self.clips.tried = true;
            self.clips_start(false);
        }
        let Some(f) = &self.clips.fetcher else {
            return;
        };
        let (_, _, got, finished, failed) = f.state();
        if finished {
            self.clips.fetcher = None;
            self.clips.have = None;
            if self.clips.asked {
                self.toast(&match (got, failed) {
                    (0, Some(_)) => "Couldn't get videos".to_string(),
                    (0, None) => "No videos found".to_string(),
                    (1, _) => "Video for 1 game".to_string(),
                    (n, _) => format!("Videos for {n} games"),
                });
            }
        }
    }

    /// After new games arrive: fetch their clips too.
    pub(super) fn clips_new_games(&mut self) {
        self.clips.tried = false;
        self.clips.have = None;
    }

    /// The Videos card in Settings › Storage, and the account cards under it.
    pub(super) fn clips_card(&mut self) {
        let ready = self.clips_ready();
        if self.clips.shown.is_none_or(|t| self.now - t > std::time::Duration::from_secs(2)) {
            self.clips.shown = Some(self.now);
            let a = self.clips_saved();
            let or_not = |s: &str| if s.is_empty() { "Not set".to_string() } else { s.to_string() };
            self.settings.set_link(Id::SsAccount, &or_not(&a.user));
            self.settings.set_link(Id::SsDev, &or_not(&a.devid));
        }
        let (value, progress, a) = match &self.clips.fetcher {
            Some(f) => {
                let (done, total, ..) = f.state();
                let p = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                (String::new(), Some(p), None)
            }
            None if !ready => ("Not set up".to_string(), None, None),
            None => {
                let have = match self.clips.have {
                    Some(n) => n,
                    None => {
                        let n = (0..self.m.games.len()).filter(|&g| self.m.clip(g).is_some()).count();
                        self.clips.have = Some(n);
                        n
                    }
                };
                let n = self.m.games.len();
                (format!("{have} of {n} games"), None, Some("Get"))
            }
        };
        if let Some(Card {
            kind:
                Kind::Task {
                    value: v,
                    busy: b,
                    progress: p,
                    a: x,
                },
            ..
        }) = self.settings.find_mut(Id::Videos)
        {
            *v = value;
            *b = false;
            *p = progress;
            *x = a;
        }
    }
}
