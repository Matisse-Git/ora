//! The library. For now it is made up: fixed recent games plus generated titles per console.

use crate::art::{ArtSpec, ConsoleLook, Form, Kind};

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
    pub shape: Shape,
    pub look: ConsoleLook,
}

/// A save state: when it was made and what the screen showed.
#[derive(Clone, Copy, Debug)]
pub struct Save {
    /// Minutes since the epoch, for ordering and labels.
    pub at: i64,
    pub shot: ArtSpec,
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
    pub fav: bool,
    pub resume: bool,
    pub saves: [Option<Save>; SLOTS],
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
            Sort::Played => {
                v.sort_by(|&a, &b| g[b].minutes.cmp(&g[a].minutes).then(title(a, b)))
            }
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
        let mut s = format!("{} · {}", game.year, game.genre);
        if game.minutes > 0 {
            let (h, m) = (game.minutes / 60, game.minutes % 60);
            if h > 0 {
                s += &format!(" · Played {} h {} min", h, m);
            } else {
                s += &format!(" · Played {} min", m);
            }
        }
        s
    }

    pub fn fake() -> Model {
        let look = |form, top, front, accent| ConsoleLook {
            form,
            top,
            front,
            accent,
        };
        let home = Form::Home { round_lid: false };
        let consoles = vec![
            Console {
                id: "nes",
                name: "Nintendo Entertainment System",
                shape: Shape::Tall,
                look: look(home, 0xD9D6CF, 0x6E6C69, 0xB8362E),
            },
            Console {
                id: "genesis",
                name: "Genesis",
                shape: Shape::Tall,
                look: look(home, 0x2C2C30, 0x1A1A1D, 0xC9302C),
            },
            Console {
                id: "gb",
                name: "Game Boy",
                shape: Shape::Square,
                look: look(Form::Tall, 0xCFCBC4, 0xCFCBC4, 0x9C2D5A),
            },
            Console {
                id: "snes",
                name: "Super Nintendo",
                shape: Shape::Wide,
                look: look(home, 0xD7D5DC, 0xA9A6B2, 0x6B5BA8),
            },
            Console {
                id: "ps1",
                name: "PlayStation",
                shape: Shape::Square,
                look: look(Form::Home { round_lid: true }, 0xD3D3CF, 0xA9A9A5, 0x4A6FC9),
            },
            Console {
                id: "n64",
                name: "Nintendo 64",
                shape: Shape::Wide,
                look: look(home, 0x3A3A40, 0x232327, 0x4A7BD0),
            },
            Console {
                id: "gba",
                name: "Game Boy Advance",
                shape: Shape::Square,
                look: look(Form::Wide, 0x5B4FA8, 0x4A408C, 0xD8D4F0),
            },
        ];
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
            });
        }
        // The first game has a few saves, so Load and the slots have something to show.
        let now = chrono::Local::now().timestamp() / 60;
        let shot = |hue: f32, flip: bool| ArtSpec {
            kind: Kind::Star,
            hue,
            flip,
        };
        games[0].saves[0] = Some(Save {
            at: now - 60 * 17,
            shot: shot(0.0, true),
        });
        games[0].saves[1] = Some(Save {
            at: now - 150,
            shot: shot(200.0, false),
        });
        games[0].saves[2] = Some(Save {
            at: now - 330,
            shot: shot(90.0, true),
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
                });
            }
        }
        Model {
            consoles,
            games,
            recent,
            sort: Sort::Title,
            fav_only: false,
        }
    }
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
