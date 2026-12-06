//! Fetching box art (see `boxart.rs`): once online, after games arrive, or from Settings ›
//! Storage. Pictures show up in the library as they land.

use super::cards::Id;
use super::App;
use crate::boxart::Wanted;
use crate::fetch::Job;

pub struct Covers {
    scraper: Option<Job>,
    /// Started from Settings, so it says how it went.
    asked: bool,
    /// Pictures already shown.
    seen: usize,
    /// Asked about once since starting, automatically.
    tried: bool,
}

impl Covers {
    pub fn new() -> Covers {
        Covers {
            scraper: None,
            asked: false,
            seen: 0,
            tried: false,
        }
    }
}

impl App {
    /// Fetches art for every game without any. `asked`: from Settings, so it also tries
    /// games that had none last time, and says how it went.
    pub(super) fn covers_start(&mut self, asked: bool) {
        if self.covers.scraper.is_some() || !self.online() {
            if asked && !self.online() {
                self.toast("Connect to Wi-Fi first");
            }
            return;
        }
        let wanted: Vec<Wanted> = (0..self.m.games.len())
            .filter(|&g| self.m.games[g].art.cover == 0)
            .filter_map(|g| {
                let dest = self.m.cover_file(g)?;
                let stem = self.m.games[g].path.as_deref()?.file_stem()?;
                Some(Wanted {
                    console: self.m.consoles[self.m.games[g].console].id,
                    stem: stem.to_string_lossy().into_owned(),
                    dest,
                })
            })
            .collect();
        if wanted.is_empty() {
            if asked {
                self.toast("Every game has box art");
            }
            return;
        }
        self.covers.tried = true;
        self.covers.asked = asked;
        self.covers.seen = 0;
        self.covers.scraper = Some(crate::boxart::start(wanted, asked));
    }

    /// Shows art as it lands, and starts fetching a little after going online.
    pub(super) fn covers_update(&mut self) {
        let settled = self
            .online_since
            .is_some_and(|t| self.now - t > std::time::Duration::from_secs(12));
        if !self.covers.tried && settled && self.splash.is_none() {
            self.covers.tried = true;
            self.covers_start(false);
        }
        let Some(s) = &self.covers.scraper else {
            return;
        };
        let st = s.state();
        let got = st.got;
        if got > self.covers.seen {
            self.covers.seen = got;
            for g in 0..self.m.games.len() {
                if self.m.games[g].art.cover == 0 {
                    self.m.find_cover(g);
                }
            }
        }
        if st.finished {
            self.covers.scraper = None;
            if self.covers.asked {
                self.toast(&fetched_text(&st, "box art", "Box art", "Box art"));
            }
        }
    }

    /// Box art has been asked about since going online and isn't being fetched now.
    pub(super) fn covers_settled(&self) -> bool {
        self.covers.tried && self.covers.scraper.is_none() && self.online()
    }

    /// After new games arrive: fetch their art too.
    pub(super) fn covers_new_games(&mut self) {
        self.covers.tried = false;
    }

    /// The Box art card in Settings › Storage.
    pub(super) fn covers_card(&mut self) {
        let (value, progress, a) = match &self.covers.scraper {
            Some(s) => (String::new(), Some(s.fraction()), None),
            None => {
                let have = self.m.games.iter().filter(|g| g.art.cover != 0).count();
                let n = self.m.games.len();
                (format!("{have} of {n} games"), None, Some("Get"))
            }
        };
        self.settings.set_task(Id::BoxArt, value, progress, a);
    }
}

/// How a fetch asked for from Settings went: "Box art for 3 games", "No videos found"….
/// `thing` names what was fetched; `one` and `many` start the sentence for 1 and n games.
pub(super) fn fetched_text(
    st: &crate::fetch::Progress,
    thing: &str,
    one: &str,
    many: &str,
) -> String {
    match (st.got, &st.failed) {
        (0, Some(_)) => format!("Couldn't get {thing}"),
        (0, None) => format!("No {thing} found"),
        (1, _) => format!("{one} for 1 game"),
        (n, _) => format!("{many} for {n} games"),
    }
}
