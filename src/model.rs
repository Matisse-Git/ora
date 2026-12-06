//! The library: real games scanned from a folder (`Model::scan`), or a made-up one for
//! working on the interface (`Model::fake`).

use crate::art::{ArtSpec, ConsoleLook, Form, Kind};
use crate::store::{self, GameData};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    /// Upright boxes: NES, Genesis.
    Tall,
    /// Square boxes: Game Boy, GBA, PlayStation.
    Square,
    /// Wide boxes: Super Nintendo, Nintendo 64.
    Wide,
}

impl Shape {
    pub fn size(self) -> (f32, f32) {
        match self {
            Shape::Tall => (219.0, 300.0),
            Shape::Square => (261.0, 261.0),
            Shape::Wide => (320.0, 232.0),
        }
    }

    pub fn cols(self) -> usize {
        match self {
            Shape::Tall => 7,
            Shape::Square => 6,
            Shape::Wide => 5,
        }
    }
}

pub struct Console {
    pub id: &'static str,
    pub name: &'static str,
    /// The name in the Americas, Europe and Japan: `name` is one of them.
    pub names: [&'static str; 3],
    pub shape: Shape,
    pub look: ConsoleLook,
}

/// A save state: when it was made and what the screen showed.
#[derive(Clone, Copy, Debug)]
pub struct Save {
    /// Minutes since the epoch, for ordering and labels.
    pub at: i64,
    pub shot: ArtSpec,
    /// A real screenshot sits next to the state file (`.stateN.png`).
    pub real: bool,
}

pub const SLOTS: usize = 8;

/// How a library shelf is ordered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Title,
    Year,
    Played,
}

pub struct Game {
    pub title: String,
    pub console: usize,
    pub year: u16,
    pub genre: &'static str,
    /// Play time in minutes; 0 means never played.
    pub minutes: u32,
    pub blurb: String,
    pub art: ArtSpec,
    /// The box art's width over height, once there is box art; tiles take its shape.
    pub aspect: Option<f32>,
    /// The newest save's screenshot (Resume point or a slot) and its width over height.
    pub shot: Option<(PathBuf, f32)>,
    pub fav: bool,
    pub resume: bool,
    pub saves: [Option<Save>; SLOTS],
    /// The game's file. Made-up games have none and run as a stand-in picture.
    pub path: Option<PathBuf>,
}

/// One tile in Home's console row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shelf {
    Favorites,
    All,
    Console(usize),
}

pub struct Model {
    pub consoles: Vec<Console>,
    pub games: Vec<Game>,
    /// Most recent first.
    pub recent: Vec<usize>,
    pub sort: Sort,
    pub fav_only: bool,
    /// Where games are scanned from: one folder per console, named by its id.
    pub games_dir: Option<PathBuf>,
    /// Where battery saves and save states go: `<saves>/<console id>/<game>.<ext>`.
    pub saves_dir: Option<PathBuf>,
    /// Favorites and play time: `library.txt`.
    pub data: Option<PathBuf>,
}

impl Model {
    /// Home's console row. Consoles without games never appear.
    pub fn shelves(&self) -> Vec<Shelf> {
        if self.games.is_empty() {
            return Vec::new();
        }
        let mut v = vec![Shelf::Favorites, Shelf::All];
        v.extend(
            (0..self.consoles.len())
                .filter(|&c| self.games.iter().any(|g| g.console == c))
                .map(Shelf::Console),
        );
        v
    }

    pub fn shelf_name(&self, s: Shelf) -> &'static str {
        match s {
            Shelf::Favorites => "Favorites",
            Shelf::All => "All games",
            Shelf::Console(i) => self.consoles[i].name,
        }
    }

    pub fn shelf_shape(&self, s: Shelf) -> Shape {
        match s {
            Shelf::Console(i) => self.consoles[i].shape,
            _ => Shape::Square,
        }
    }

    /// Games on a shelf, in the chosen order.
    pub fn shelf_games(&self, s: Shelf) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.games.len())
            .filter(|&i| match s {
                Shelf::Favorites => self.games[i].fav,
                Shelf::All => true,
                Shelf::Console(c) => self.games[i].console == c,
            })
            .filter(|&i| !self.fav_only || self.games[i].fav)
            .collect();
        let g = &self.games;
        let title = |a: usize, b: usize| sort_key(&g[a].title).cmp(&sort_key(&g[b].title));
        match self.sort {
            Sort::Title => v.sort_by(|&a, &b| title(a, b)),
            Sort::Year => v.sort_by(|&a, &b| g[a].year.cmp(&g[b].year).then(title(a, b))),
            Sort::Played => v.sort_by(|&a, &b| g[b].minutes.cmp(&g[a].minutes).then(title(a, b))),
        }
        v
    }

    /// Used slots, newest first.
    pub fn saves_newest(&self, g: usize) -> Vec<usize> {
        let s = &self.games[g].saves;
        let mut v: Vec<usize> = (0..SLOTS).filter(|&i| s[i].is_some()).collect();
        v.sort_by_key(|&i| std::cmp::Reverse(s[i].map_or(0, |x| x.at)));
        v
    }

    /// A library with nothing in it, as after a first boot with an empty card.
    pub fn empty() -> Model {
        let mut m = Model::fake();
        m.games.clear();
        m.recent.clear();
        m
    }

    pub fn meta(&self, g: usize) -> String {
        let game = &self.games[g];
        let mut parts = Vec::new();
        if game.year > 0 {
            parts.push(game.year.to_string());
        }
        if !game.genre.is_empty() {
            parts.push(game.genre.to_string());
        }
        if game.minutes > 0 {
            let (h, m) = (game.minutes / 60, game.minutes % 60);
            parts.push(if h > 0 {
                format!("Played {} h {} min", h, m)
            } else {
                format!("Played {} min", m)
            });
        }
        if parts.is_empty() {
            parts.push(self.consoles[game.console].name.to_string());
        }
        parts.join(" · ")
    }

    /// Where a game's box art goes: `<games>/../art/<console id>/<file name>.png`, beside
    /// the games folder (`/ora/art` on the handheld).
    pub fn cover_file(&self, g: usize) -> Option<PathBuf> {
        let game = &self.games[g];
        let stem = game.path.as_deref()?.file_stem()?;
        let dir = self.games_dir.as_deref()?.parent()?.join("art");
        let mut name = stem.to_os_string();
        name.push(".png");
        Some(dir.join(self.consoles[game.console].id).join(name))
    }

    /// Where a game's gameplay clip goes: `<games>/../videos/<console id>/<file name>.mp4`.
    pub fn clip_file(&self, g: usize) -> Option<PathBuf> {
        let game = &self.games[g];
        let stem = game.path.as_deref()?.file_stem()?;
        let dir = self.games_dir.as_deref()?.parent()?.join("videos");
        let mut name = stem.to_os_string();
        name.push(".mp4");
        Some(dir.join(self.consoles[game.console].id).join(name))
    }

    /// The game's clip, if it has one.
    pub fn clip(&self, g: usize) -> Option<PathBuf> {
        self.clip_file(g).filter(|p| p.is_file())
    }

    /// Where the library's settings live: `<games>/../system`.
    pub fn system_dir(&self) -> Option<PathBuf> {
        Some(self.games_dir.as_deref()?.parent()?.join("system"))
    }

    /// Shows the game's box art if it has some. Returns true if it does.
    pub fn find_cover(&mut self, g: usize) -> bool {
        match self.cover_file(g).filter(|p| p.is_file()) {
            Some(p) => {
                self.games[g].aspect = png_aspect(&p);
                self.games[g].art.cover = crate::art::cover_id(&p);
                true
            }
            None => false,
        }
    }

    /// Where game `g` keeps a save file: `ext` is `srm`, `resume`, `state3` and so on.
    pub fn save_file(&self, g: usize, ext: &str) -> Option<PathBuf> {
        let game = &self.games[g];
        let stem = game
            .path
            .as_ref()?
            .file_stem()?
            .to_string_lossy()
            .into_owned();
        let dir = self
            .saves_dir
            .as_ref()?
            .join(self.consoles[game.console].id);
        Some(dir.join(format!("{stem}.{ext}")))
    }

    /// Reads the save states and Resume point of game `g` from disk.
    pub fn read_saves(&mut self, g: usize) {
        let mut saves = [None; SLOTS];
        for (i, slot) in saves.iter_mut().enumerate() {
            let Some(p) = self.save_file(g, &format!("state{}", i + 1)) else {
                continue;
            };
            if let Some(at) = modified(&p) {
                let png = p.with_extension(format!("state{}.png", i + 1));
                *slot = Some(Save {
                    at,
                    shot: self.games[g].art,
                    real: png.exists(),
                });
            }
        }
        let resume = self.save_file(g, "resume").is_some_and(|p| p.exists());
        let shot = std::iter::once("resume".to_string())
            .chain((1..=SLOTS).map(|i| format!("state{i}")))
            .filter_map(|ext| {
                let png = self.save_file(g, &ext)?.with_extension(format!("{ext}.png"));
                let t = std::fs::metadata(&png).and_then(|m| m.modified()).ok()?;
                Some((t, png))
            })
            .max_by_key(|(t, _)| *t)
            .and_then(|(_, png)| Some((png_aspect(&png)?, png)))
            .map(|(a, png)| (png, a));
        let game = &mut self.games[g];
        game.saves = saves;
        game.resume = resume;
        game.shot = shot;
    }

    /// The real library: `<games>/<console id>/*` by file type, with saves from `saves`.
    /// Recent games are the ones with save files, newest first.
    pub fn scan(games_dir: &Path, saves_dir: &Path, data: Option<&Path>) -> Model {
        let consoles = consoles();
        let known = data.map(store::load_library).unwrap_or_default();
        let mut games = Vec::new();
        for (c, con) in consoles.iter().enumerate() {
            let Ok(dir) = std::fs::read_dir(games_dir.join(con.id)) else {
                continue;
            };
            let mut files: Vec<PathBuf> = dir
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .filter(|p| {
                    p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                        let e = e.to_ascii_lowercase();
                        spec(con.id).is_some_and(|c| c.exts.contains(&e.as_str()))
                    })
                })
                .collect();
            files.sort();
            for path in files {
                let stem = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let title = clean_title(&stem);
                games.push(Game {
                    art: art_for(&title),
                    title,
                    console: c,
                    year: 0,
                    genre: "",
                    minutes: 0,
                    blurb: String::new(),
                    fav: false,
                    resume: false,
                    saves: [None; SLOTS],
                    path: Some(path),
                    aspect: None,
                    shot: None,
                });
            }
        }
        let mut m = Model {
            consoles,
            games,
            recent: Vec::new(),
            sort: Sort::Title,
            fav_only: false,
            games_dir: Some(games_dir.to_path_buf()),
            saves_dir: Some(saves_dir.to_path_buf()),
            data: data.map(Path::to_path_buf),
        };
        for g in 0..m.games.len() {
            if let Some(d) = m.data_key(g).and_then(|k| known.get(&k).copied()) {
                m.games[g].fav = d.fav;
                m.games[g].minutes = d.minutes;
            }
        }
        let mut played: Vec<(i64, usize)> = Vec::new();
        for g in 0..m.games.len() {
            m.find_cover(g);
            m.read_saves(g);
            let newest = ["srm", "resume"]
                .iter()
                .filter_map(|e| m.save_file(g, e))
                .filter_map(|p| modified(&p))
                .chain(m.games[g].saves.iter().flatten().map(|s| s.at))
                .max();
            if let Some(t) = newest {
                played.push((t, g));
            }
        }
        played.sort_by_key(|&(t, _)| std::cmp::Reverse(t));
        m.recent = played.iter().map(|&(_, g)| g).take(12).collect();
        // Then the newest games on the card, so Home's row is never empty.
        let mut added: Vec<(i64, usize)> = (0..m.games.len())
            .filter(|g| !m.recent.contains(g))
            .map(|g| {
                (
                    m.games[g].path.as_deref().and_then(modified).unwrap_or(0),
                    g,
                )
            })
            .collect();
        added.sort_by_key(|&(t, _)| std::cmp::Reverse(t));
        let room = 12usize.saturating_sub(m.recent.len());
        m.recent
            .extend(added.into_iter().map(|(_, g)| g).take(room));
        m
    }

    pub fn fake() -> Model {
        let consoles = consoles();
        let mut games = Vec::new();
        let named = [
            ("Starfall Courier", 3, 1994, "Adventure", 400, Kind::Star, "A night courier crosses a sleeping kingdom with letters that must arrive before dawn."),
            ("Moss and Lantern", 6, 2003, "Puzzle", 215, Kind::Moss, "Guide a small lantern through overgrown ruins, lighting the way for whatever follows."),
            ("Tidebreaker", 4, 1998, "Action", 532, Kind::Tide, "Sail the last ship out of a drowned city and outrun the tide that took it."),
            ("Pocket Rally 97", 5, 1997, "Racing", 88, Kind::Rally, "Desert stages, a borrowed car and a co-driver who refuses to read the notes."),
            ("Ember Keep", 0, 1988, "Platformer", 46, Kind::Ember, "One knight, one torch and a castle that rearranges itself every night."),
        ];
        for (title, console, year, genre, minutes, kind, blurb) in named {
            games.push(Game {
                title: title.into(),
                console,
                year,
                genre,
                minutes,
                blurb: blurb.into(),
                art: ArtSpec::new(kind),
                fav: true,
                resume: true,
                saves: [None; SLOTS],
                path: None,
                aspect: None,
                shot: None,
            });
        }
        // The first game has a few saves, so Load and the slots have something to show.
        let now = chrono::Local::now().timestamp() / 60;
        let shot = |hue: f32, flip: bool| ArtSpec {
            kind: Kind::Star,
            hue,
            flip,
            cover: 0,
        };
        games[0].saves[0] = Some(Save {
            at: now - 60 * 17,
            shot: shot(0.0, true),
            real: false,
        });
        games[0].saves[1] = Some(Save {
            at: now - 150,
            shot: shot(200.0, false),
            real: false,
        });
        games[0].saves[2] = Some(Save {
            at: now - 330,
            shot: shot(90.0, true),
            real: false,
        });
        let recent = vec![0, 1, 2, 3, 4];
        let counts = [41, 36, 28, 142, 57, 22, 96];
        let mut rng = Rng(0x0A7A_2026);
        for (c, &n) in counts.iter().enumerate() {
            let have = games.iter().filter(|g| g.console == c).count();
            for _ in have..n {
                let title = rng.title();
                let kinds = [
                    Kind::Star,
                    Kind::Moss,
                    Kind::Tide,
                    Kind::Rally,
                    Kind::Ember,
                    Kind::Dusk,
                ];
                let art = ArtSpec {
                    kind: kinds[rng.below(6)],
                    hue: (rng.below(12) * 30) as f32,
                    flip: rng.below(2) == 1,
                    cover: 0,
                };
                let genre = GENRES[rng.below(GENRES.len())];
                let year = 1985 + rng.below(20) as u16;
                let played = rng.below(4) == 0;
                games.push(Game {
                    blurb: rng.blurb(),
                    title,
                    console: c,
                    year: match c {
                        0 => 1985 + rng.below(9) as u16,
                        2 => 1989 + rng.below(10) as u16,
                        6 => 2001 + rng.below(6) as u16,
                        _ => year,
                    },
                    genre,
                    minutes: if played {
                        10 + rng.below(900) as u32
                    } else {
                        0
                    },
                    art,
                    fav: rng.below(40) == 0,
                    resume: played,
                    saves: [None; SLOTS],
                    path: None,
                    aspect: None,
                    shot: None,
                });
            }
        }
        Model {
            consoles,
            games,
            recent,
            sort: Sort::Title,
            fav_only: false,
            games_dir: None,
            saves_dir: None,
            data: None,
        }
    }

    /// Console names as said in the Americas (0), Europe (1) or Japan (2).
    pub fn set_region(&mut self, r: usize) {
        for c in self.consoles.iter_mut() {
            c.name = c.names[r.min(2)];
        }
    }

    /// `<console id>/<file name>`: how `library.txt` knows a game.
    fn data_key(&self, g: usize) -> Option<String> {
        let game = &self.games[g];
        let file = game.path.as_ref()?.file_name()?.to_string_lossy().into_owned();
        Some(format!("{}/{}", self.consoles[game.console].id, file))
    }

    /// Writes favorites and play time to `library.txt`, keeping what it says about games
    /// that aren't on the card now.
    pub fn save_data(&self) {
        let Some(p) = &self.data else {
            return;
        };
        let mut all = store::load_library(p);
        for g in 0..self.games.len() {
            if let Some(k) = self.data_key(g) {
                let game = &self.games[g];
                all.insert(
                    k,
                    GameData {
                        fav: game.fav,
                        minutes: game.minutes,
                    },
                );
            }
        }
        store::save_library(p, &all);
    }

    /// Deletes game `g`'s files from the card: a .cue's tracks and an .m3u's discs too.
    /// Its saves stay.
    pub fn delete_files(&self, g: usize) -> std::io::Result<()> {
        let Some(path) = self.games[g].path.clone() else {
            return Ok(());
        };
        let mut files = vec![path.clone()];
        let mut i = 0;
        while i < files.len() {
            files.extend(listed_files(&files[i]));
            i += 1;
        }
        for f in files.iter().skip(1) {
            let _ = std::fs::remove_file(f);
        }
        std::fs::remove_file(&path)
    }
}

/// The files a .cue (its FILE lines) or an .m3u (one per line) points to, next to it.
fn listed_files(p: &Path) -> Vec<PathBuf> {
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let Some(dir) = p.parent() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(p) else {
        return Vec::new();
    };
    let names: Vec<String> = match ext.as_deref() {
        Some("cue") => text
            .lines()
            .filter_map(|l| {
                let l = l.trim();
                let rest = l.strip_prefix("FILE ").or_else(|| l.strip_prefix("file "))?;
                let name = if let Some(q) = rest.strip_prefix('"') {
                    q.split('"').next()?
                } else {
                    rest.split_whitespace().next()?
                };
                Some(name.to_string())
            })
            .collect(),
        Some("m3u") => text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(str::to_string)
            .collect(),
        _ => return Vec::new(),
    };
    names
        .into_iter()
        // Only files in the same folder: never a path that climbs out of it.
        .filter(|n| !n.contains('/') && !n.contains('\\') && n != ".." && n != ".")
        .map(|n| dir.join(n))
        .filter(|f| f.is_file())
        .collect()
}

/// Everything ora knows about one console. Adding a console is one entry in `CONSOLES`
/// (and its games folder in `S20storage`).
pub struct Spec {
    /// The games folder's name, and the key in `library.txt`.
    pub id: &'static str,
    /// The name in the Americas, Europe and Japan.
    pub names: [&'static str; 3],
    pub shape: Shape,
    pub look: ConsoleLook,
    /// File types its games come in.
    pub exts: &'static [&'static str],
    /// The libretro core's file name (`<core>_libretro.so`) and the name its makers use.
    pub core: (&'static str, &'static str),
    /// The libretro-thumbnails repositories with its box art, best first.
    pub thumbs: &'static [&'static str],
    /// ScreenScraper's system number.
    pub screenscraper: u32,
}

const HOME: Form = Form::Home { round_lid: false };

const fn look(form: Form, top: u32, front: u32, accent: u32) -> ConsoleLook {
    ConsoleLook {
        form,
        top,
        front,
        accent,
    }
}

/// The consoles ora knows, in Home's order.
pub const CONSOLES: [Spec; 7] = [
    Spec {
        id: "nes",
        names: ["Nintendo Entertainment System", "Nintendo Entertainment System", "Famicom"],
        shape: Shape::Tall,
        look: look(HOME, 0xD9D6CF, 0x6E6C69, 0xB8362E),
        exts: &["nes", "fds", "unf", "unif"],
        core: ("fceumm", "FCEUmm"),
        thumbs: &["Nintendo_-_Nintendo_Entertainment_System"],
        screenscraper: 3,
    },
    Spec {
        id: "genesis",
        names: ["Genesis", "Mega Drive", "Mega Drive"],
        shape: Shape::Tall,
        look: look(HOME, 0x2C2C30, 0x1A1A1D, 0xC9302C),
        exts: &["md", "gen", "smd", "bin"],
        core: ("genesis_plus_gx", "Genesis Plus GX"),
        thumbs: &["Sega_-_Mega_Drive_-_Genesis"],
        screenscraper: 1,
    },
    Spec {
        id: "gb",
        names: ["Game Boy", "Game Boy", "Game Boy"],
        shape: Shape::Square,
        look: look(Form::Tall, 0xCFCBC4, 0xCFCBC4, 0x9C2D5A),
        exts: &["gb", "gbc"],
        core: ("gambatte", "Gambatte"),
        // Game Boy Color games share the folder, so both collections are searched.
        thumbs: &["Nintendo_-_Game_Boy", "Nintendo_-_Game_Boy_Color"],
        screenscraper: 9,
    },
    Spec {
        id: "snes",
        names: ["Super Nintendo", "Super Nintendo", "Super Famicom"],
        shape: Shape::Wide,
        look: look(HOME, 0xD7D5DC, 0xA9A6B2, 0x6B5BA8),
        exts: &["sfc", "smc"],
        core: ("snes9x", "Snes9x"),
        thumbs: &["Nintendo_-_Super_Nintendo_Entertainment_System"],
        screenscraper: 4,
    },
    Spec {
        id: "ps1",
        names: ["PlayStation", "PlayStation", "PlayStation"],
        shape: Shape::Square,
        look: look(Form::Home { round_lid: true }, 0xD3D3CF, 0xA9A9A5, 0x4A6FC9),
        exts: &["cue", "chd", "pbp", "m3u"],
        core: ("pcsx_rearmed", "PCSX ReARMed"),
        thumbs: &["Sony_-_PlayStation"],
        screenscraper: 57,
    },
    Spec {
        id: "n64",
        names: ["Nintendo 64", "Nintendo 64", "Nintendo 64"],
        shape: Shape::Wide,
        look: look(HOME, 0x3A3A40, 0x232327, 0x4A7BD0),
        exts: &["n64", "z64", "v64"],
        // Not in the image yet: it needs OpenGL, which ora's frontend doesn't offer.
        core: ("mupen64plus_next", "Mupen64Plus-Next"),
        thumbs: &["Nintendo_-_Nintendo_64"],
        screenscraper: 14,
    },
    Spec {
        id: "gba",
        names: ["Game Boy Advance", "Game Boy Advance", "Game Boy Advance"],
        shape: Shape::Square,
        look: look(Form::Wide, 0x5B4FA8, 0x4A408C, 0xD8D4F0),
        exts: &["gba"],
        core: ("mgba", "mGBA"),
        thumbs: &["Nintendo_-_Game_Boy_Advance"],
        screenscraper: 12,
    },
];

/// The console with games folder `id`.
pub fn spec(id: &str) -> Option<&'static Spec> {
    CONSOLES.iter().find(|c| c.id == id)
}

fn consoles() -> Vec<Console> {
    CONSOLES
        .iter()
        .map(|c| Console {
            id: c.id,
            name: c.names[0],
            names: c.names,
            shape: c.shape,
            look: c.look,
        })
        .collect()
}

/// "Starfall Courier (USA) (Rev 1) [!]" becomes "Starfall Courier".
fn clean_title(stem: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for ch in stem.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(if ch == '_' { ' ' } else { ch }),
            _ => {}
        }
    }
    let t = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        stem.to_string()
    } else {
        t
    }
}

/// Painted art until there is box art: picked from the title, so it stays the same.
fn art_for(title: &str) -> ArtSpec {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in title.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    let kinds = [
        Kind::Star,
        Kind::Moss,
        Kind::Tide,
        Kind::Rally,
        Kind::Ember,
        Kind::Dusk,
    ];
    ArtSpec {
        kind: kinds[(h % 6) as usize],
        hue: ((h >> 8) % 12 * 30) as f32,
        flip: (h >> 16) & 1 == 1,
        cover: 0,
    }
}

/// A PNG's width over height, from its header.
pub fn png_aspect(p: &Path) -> Option<f32> {
    use std::io::Read;
    let mut b = [0u8; 24];
    std::fs::File::open(p).ok()?.read_exact(&mut b).ok()?;
    if &b[..4] != [0x89, b'P', b'N', b'G'] {
        return None;
    }
    let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]) as f32;
    let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]) as f32;
    (w > 0.0 && h > 0.0).then(|| w / h)
}

/// A file's modification time in minutes since the epoch.
fn modified(p: &Path) -> Option<i64> {
    let t = std::fs::metadata(p).ok()?.modified().ok()?;
    let secs = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(secs as i64 / 60)
}

/// "Today, 12:04", "Yesterday, 21:40" or "3 Dec, 9:15" for a save made at `at` minutes.
pub fn when(at: i64) -> String {
    use chrono::{Local, TimeZone};
    let Some(t) = Local.timestamp_opt(at * 60, 0).single() else {
        return String::new();
    };
    let today = Local::now().date_naive();
    let d = t.date_naive();
    let day = if d == today {
        "Today".to_string()
    } else if Some(d) == today.pred_opt() {
        "Yesterday".to_string()
    } else {
        t.format("%-d %b").to_string()
    };
    format!("{}, {}", day, t.format("%-H:%M"))
}

/// Sort ignoring a leading "The".
pub fn sort_key(t: &str) -> String {
    let t = t.strip_prefix("The ").unwrap_or(t);
    t.to_lowercase()
}

const GENRES: [&str; 8] = [
    "Adventure",
    "Action",
    "Platformer",
    "Puzzle",
    "Racing",
    "Role-playing",
    "Shooter",
    "Sports",
];
const ADJ: [&str; 24] = [
    "Silver", "Hollow", "Crimson", "Quiet", "Iron", "Paper", "Lucky", "Northern", "Velvet",
    "Broken", "Golden", "Wild", "Lost", "Neon", "Little", "Electric", "Distant", "Cobalt", "Amber",
    "Rusty", "Frozen", "Midnight", "Secret", "Burning",
];
const NOUN: [&str; 28] = [
    "Harbor", "Comet", "Lantern", "Orchard", "Engine", "Falcon", "Garden", "Tower", "Signal",
    "Meadow", "Circuit", "Canyon", "Arcade", "Voyage", "Kingdom", "Island", "Beacon", "Rocket",
    "Station", "Forest", "Saga", "Rider", "Odyssey", "Quest", "Planet", "Echo", "Pilot", "Relay",
];
const PLACE: [&str; 12] = [
    "the Deep",
    "Glass Bay",
    "the North",
    "Ninefold",
    "Sunreach",
    "the Low Sky",
    "Kestrel Point",
    "Marrow",
    "the Tides",
    "Old Vale",
    "Starhold",
    "Dunmore",
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn title(&mut self) -> String {
        match self.below(6) {
            0 => format!(
                "{} {}",
                ADJ[self.below(ADJ.len())],
                NOUN[self.below(NOUN.len())]
            ),
            1 => format!(
                "The {} {}",
                ADJ[self.below(ADJ.len())],
                NOUN[self.below(NOUN.len())]
            ),
            2 => format!(
                "{} of {}",
                NOUN[self.below(NOUN.len())],
                PLACE[self.below(PLACE.len())]
            ),
            3 => format!(
                "{} {} {}",
                ADJ[self.below(ADJ.len())],
                NOUN[self.below(NOUN.len())],
                2 + self.below(3)
            ),
            4 => format!(
                "{} {}",
                NOUN[self.below(NOUN.len())],
                NOUN[self.below(NOUN.len())]
            ),
            _ => format!(
                "{} {}: {}",
                ADJ[self.below(ADJ.len())],
                NOUN[self.below(NOUN.len())],
                PLACE[self.below(PLACE.len())]
            ),
        }
    }

    fn blurb(&mut self) -> String {
        let a = ADJ[self.below(ADJ.len())].to_lowercase();
        let n = NOUN[self.below(NOUN.len())].to_lowercase();
        let p = PLACE[self.below(PLACE.len())];
        match self.below(4) {
            0 => format!(
                "Cross {} in search of a {} {} that only appears after the last train leaves.",
                p, a, n
            ),
            1 => format!(
                "A {} {} has gone dark over {}. Someone has to climb up and see why.",
                a, n, p
            ),
            2 => format!(
                "Build, race and rebuild your {} {} across twelve courses around {}.",
                a, n, p
            ),
            _ => format!(
                "Short levels, sharp controls and a {} {} hidden somewhere in {}.",
                a, n, p
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_table_is_whole() {
        for (i, c) in CONSOLES.iter().enumerate() {
            assert!(CONSOLES[..i].iter().all(|d| d.id != c.id), "{} twice", c.id);
            assert!(!c.exts.is_empty() && !c.thumbs.is_empty(), "{} lacks files or art", c.id);
            assert!(c.names.contains(&c.names[0]));
            // No two consoles claim the same file type, or a game would land in both.
            for d in &CONSOLES[..i] {
                assert!(c.exts.iter().all(|e| !d.exts.contains(e)), "{} and {}", c.id, d.id);
            }
        }
        assert_eq!(spec("ps1").map(|c| c.core.0), Some("pcsx_rearmed"));
        assert!(spec("gbc").is_none());
    }
}
