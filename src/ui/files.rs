//! Files: the card and any USB drive, folder by folder. A list on the left, a preview on
//! the right; X opens the actions for the marked rows (Y marks) or the focused one. Copies
//! and moves run in a thread with their progress at the top, and you can keep browsing.

use super::keys::Field;
use super::{App, Screen, EDGE, HINT_H, LR};
use crate::anim::{Fade, Spring, GLIDE};
use crate::art::Icon;
use crate::files::{self, Kind, Later, Op, Worker};
use crate::gfx::{black, hex, white, H, RR, W};
use crate::input::{Button, Press};
use crate::text::{self, Style};
use crate::video::Player;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const LIST_X: f32 = EDGE;
const LIST_Y: f32 = 168.0;
const LIST_W: f32 = 1000.0;
const ROW_H: f32 = 96.0;
const GAP: f32 = 8.0;
/// How far down rows stay whole; below it they fade.
const LIST_END: f32 = 888.0;
const PV_X: f32 = 1196.0;
const PV_W: f32 = 628.0;
const PV_H: f32 = 452.0;
const ACT_H: f32 = 88.0;
const CORAL_TEXT: u32 = 0xFF8A7E;
/// A video in the preview starts once focus has rested this long.
const CLIP_WAIT: Duration = Duration::from_millis(700);

const NAME: Style = Style { size: 32.0, line: 40.0, weight: 700, track: 0.0 };
const SMALL: Style = Style { size: 26.0, line: 34.0, weight: 600, track: 0.0 };
const SMALL_B: Style = Style { size: 26.0, line: 34.0, weight: 700, track: 0.0 };
const CRUMB: Style = Style { size: 30.0, line: 40.0, weight: 700, track: 0.0 };
const CRUMB_LAST: Style = Style { size: 30.0, line: 40.0, weight: 800, track: 0.0 };
const BTN: Style = Style { size: 32.0, line: 40.0, weight: 800, track: 0.0 };
const DLG_TITLE: Style = Style { size: 44.0, line: 52.0, weight: 800, track: 0.0 };
const SWITCH_L: Style = Style { size: 30.0, line: 38.0, weight: 700, track: 0.0 };
const SUB: Style = Style { size: 24.0, line: 32.0, weight: 600, track: 0.0 };
const PAGE: Style = Style { size: 28.0, line: 38.0, weight: 500, track: 0.0 };

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RowKind {
    Card,
    Usb,
    Shortcut(Icon),
    File(Kind),
}

#[derive(Clone)]
struct Row {
    /// What the row says: a game's title, a console's name, or the file name.
    name: String,
    path: PathBuf,
    kind: RowKind,
    size: u64,
    changed: Option<SystemTime>,
    /// Right side of the row: free space, a count or a size.
    meta: String,
    game: Option<usize>,
}

impl Row {
    fn opens(&self) -> bool {
        !matches!(self.kind, RowKind::File(k) if k != Kind::Folder)
    }

    fn file_name(&self) -> String {
        self.path
            .file_name()
            .map_or(String::new(), |s| s.to_string_lossy().into_owned())
    }
}

struct Level {
    /// None is the top: places and shortcuts.
    dir: Option<PathBuf>,
    title: String,
    rows: Vec<Row>,
    focus: usize,
    /// Rows before the gap, at the top level.
    places: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    Copy,
    Move,
    Rename,
    NewFolder,
    Info,
    Delete,
    Eject,
}

impl Act {
    fn label(self) -> &'static str {
        match self {
            Act::Copy => "Copy",
            Act::Move => "Move",
            Act::Rename => "Rename",
            Act::NewFolder => "New folder",
            Act::Info => "Info",
            Act::Delete => "Delete",
            Act::Eject => "Eject",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Act::Copy => Icon::Copy,
            Act::Move => Icon::Move,
            Act::Rename => Icon::Pencil,
            Act::NewFolder => Icon::FolderAdd,
            Act::Info => Icon::Info,
            Act::Delete => Icon::Trash,
            Act::Eject => Icon::Eject,
        }
    }
}

struct Panel {
    rows: Vec<Row>,
    title: String,
    acts: Vec<Act>,
    focus: usize,
}

enum Dialog {
    /// Deleting `rows`; `extras` also deletes the games' saves, box art and video.
    Delete {
        rows: Vec<Row>,
        title: String,
        extras: Option<(bool, String)>,
        focus: usize,
    },
    /// Names already in the folder being pasted into: Replace or Keep both.
    Clash { title: String, focus: usize },
    Info { title: String, facts: Vec<(String, String)> },
}

struct Clip {
    op: Op,
    rows: Vec<PathBuf>,
    what: String,
}

enum View {
    Picture { all: Vec<PathBuf>, i: usize, still: Option<Player> },
    Video { player: Option<Player>, at: Instant },
    Text { name: String, lines: Vec<String>, top: usize },
}

/// A place's space by what uses it: games, videos, box art, saves.
type Usage = Vec<(&'static str, u64)>;

pub struct FilesState {
    levels: Vec<Level>,
    marks: Vec<PathBuf>,
    scroll: Spring,
    slide: Spring,
    pv: Fade,
    pv_for: Option<PathBuf>,
    player: Option<Player>,
    player_for: Option<PathBuf>,
    usage: Option<(PathBuf, Later<Usage>)>,
    panel: Option<Panel>,
    dialog: Option<Dialog>,
    /// What Copy or Move picked up, waiting for Start.
    clip: Option<Clip>,
    job: Option<Worker>,
    /// The folders the job writes to and reads from, to stop it if the drive goes.
    job_dirs: Vec<PathBuf>,
    view: Option<View>,
    /// The games folder changed: the library is scanned again on the way out.
    pub dirty: bool,
    usb_was: bool,
}

impl FilesState {
    pub fn new() -> FilesState {
        FilesState {
            levels: Vec::new(),
            marks: Vec::new(),
            scroll: Spring::px(0.0, GLIDE),
            slide: Spring::px(0.0, GLIDE),
            pv: Fade::new(1.0, 120.0, 120.0),
            pv_for: None,
            player: None,
            player_for: None,
            usage: None,
            panel: None,
            dialog: None,
            clip: None,
            job: None,
            job_dirs: Vec::new(),
            view: None,
            dirty: false,
            usb_was: false,
        }
    }

    fn lv(&self) -> &Level {
        self.levels.last().unwrap()
    }

    fn lv_mut(&mut self) -> &mut Level {
        self.levels.last_mut().unwrap()
    }

    fn focused(&self) -> Option<&Row> {
        let l = self.levels.last()?;
        l.rows.get(l.focus)
    }
}

/// "3 Dec".
fn day(t: Option<SystemTime>) -> String {
    use chrono::{DateTime, Local};
    t.map(|t| DateTime::<Local>::from(t).format("%-d %b").to_string())
        .unwrap_or_default()
}

/// Sizes as people say them, down to bytes.
fn bytes(b: u64) -> String {
    match b {
        0..1_000 => format!("{b} bytes"),
        1_000..1_000_000 => format!("{} KB", b / 1_000),
        _ => crate::platform::size(b),
    }
}

/// "2 games", "1 item".
fn count_of(rows: &[Row]) -> String {
    let games = rows.iter().all(|r| r.game.is_some());
    let n = rows.len();
    match (games, n) {
        (_, 1) => rows[0].name.clone(),
        (true, n) => format!("{n} games"),
        (false, n) => format!("{n} items"),
    }
}

impl App {
    /// The card's ORA partition: the folder the games folder is in.
    fn files_root(&self) -> Option<PathBuf> {
        let g = self.m.games_dir.as_deref()?;
        let g = std::fs::canonicalize(g).unwrap_or_else(|_| g.to_path_buf());
        g.parent().map(Path::to_path_buf)
    }

    fn files_usb_dir(&self) -> Option<PathBuf> {
        self.usb.drive().map(|d| d.dir)
    }

    /// Settings › Storage › Files.
    pub(super) fn files_open(&mut self) {
        if self.play.game.is_some() {
            self.toast("Quit the game to open Files");
            return;
        }
        let top = self.files_top();
        let f = &mut self.files;
        f.levels = vec![top];
        f.marks.clear();
        f.panel = None;
        f.dialog = None;
        f.view = None;
        f.scroll.jump(0.0);
        f.slide.jump(0.0);
        f.pv_for = None;
        f.usb_was = self.usb.drive().is_some();
        self.go(Screen::Files);
    }

    fn files_top(&self) -> Level {
        let mut rows = Vec::new();
        let root = self.files_root();
        let free = |p: &Path| {
            crate::platform::storage(p)
                .map(|(f, _)| format!("{} free", crate::platform::size(f)))
                .unwrap_or_default()
        };
        if let Some(r) = &root {
            rows.push(Row {
                name: "ORA card".into(),
                path: r.clone(),
                kind: RowKind::Card,
                size: 0,
                changed: None,
                meta: free(r),
                game: None,
            });
        }
        if let Some(u) = self.files_usb_dir() {
            rows.push(Row {
                name: "USB drive".into(),
                meta: free(&u),
                path: u,
                kind: RowKind::Usb,
                size: 0,
                changed: None,
                game: None,
            });
        }
        let places = rows.len();
        if let Some(r) = &root {
            let bios = std::fs::canonicalize(&self.emu.system).unwrap_or(self.emu.system.clone());
            let cuts = [
                ("Games", r.join("games"), Icon::Game),
                ("Saves", r.join("saves"), Icon::Save),
                ("Box art", r.join("art"), Icon::Picture),
                ("Videos", r.join("videos"), Icon::Film),
                ("BIOS", bios, Icon::Chip),
            ];
            for (name, p, icon) in cuts {
                if p.is_dir() {
                    rows.push(Row {
                        name: name.into(),
                        meta: files::count(&p).to_string(),
                        path: p,
                        kind: RowKind::Shortcut(icon),
                        size: 0,
                        changed: None,
                        game: None,
                    });
                }
            }
        }
        Level {
            dir: None,
            title: "Files".into(),
            rows,
            focus: 0,
            places,
        }
    }

    /// The rows of folder `dir`. Games show their titles, console folders their names.
    fn files_list(&self, dir: &Path) -> Vec<Row> {
        let by_path: HashMap<PathBuf, usize> = self
            .m
            .games
            .iter()
            .enumerate()
            .filter_map(|(i, g)| {
                let p = g.path.as_ref()?;
                Some((std::fs::canonicalize(p).unwrap_or(p.clone()), i))
            })
            .collect();
        let root = self.files_root();
        let in_media = root.as_ref().is_some_and(|r| {
            ["games", "saves", "art", "videos"]
                .iter()
                .any(|s| dir == r.join(s))
        });
        let mut rows: Vec<Row> = files::list(dir)
            .unwrap_or_default()
            .into_iter()
            .map(|e| {
                let game = (e.kind == Kind::Game).then(|| by_path.get(&e.path).copied()).flatten();
                let mut name = e.name.clone();
                if let Some(g) = game {
                    name = self.m.games[g].title.clone();
                } else if e.kind == Kind::Folder && root.as_deref() == Some(dir) {
                    let own = [
                        ("games", "Games"),
                        ("saves", "Saves"),
                        ("art", "Box art"),
                        ("videos", "Videos"),
                        ("bios", "BIOS"),
                        ("system", "System"),
                    ];
                    if let Some((_, n)) = own.iter().find(|(d, _)| *d == e.name) {
                        name = n.to_string();
                    }
                } else if e.kind == Kind::Folder && in_media {
                    if let Some(c) = self.m.consoles.iter().find(|c| c.id == e.name) {
                        name = c.name.to_string();
                    }
                }
                let meta = if e.kind == Kind::Folder {
                    files::count(&e.path).to_string()
                } else {
                    bytes(e.size)
                };
                Row {
                    name,
                    path: e.path,
                    kind: RowKind::File(e.kind),
                    size: e.size,
                    changed: e.changed,
                    meta,
                    game,
                }
            })
            .collect();
        rows.sort_by(|a, b| {
            let fa = a.kind == RowKind::File(Kind::Folder);
            let fb = b.kind == RowKind::File(Kind::Folder);
            fb.cmp(&fa)
                .then_with(|| crate::model::sort_key(&a.name).cmp(&crate::model::sort_key(&b.name)))
        });
        rows
    }

    /// Lists the open folder again, keeping focus on the same file if it's still there.
    fn files_refresh(&mut self) {
        let keep = self.files.focused().map(|r| r.path.clone());
        let Some(l) = self.files.levels.last() else {
            return;
        };
        let new = match l.dir.clone() {
            Some(d) => {
                let title = l.title.clone();
                Level {
                    rows: self.files_list(&d),
                    dir: Some(d),
                    title,
                    focus: 0,
                    places: 0,
                }
            }
            None => self.files_top(),
        };
        let focus = keep
            .and_then(|k| new.rows.iter().position(|r| r.path == k))
            .unwrap_or(l.focus.min(new.rows.len().saturating_sub(1)));
        *self.files.lv_mut() = Level { focus, ..new };
        let paths: Vec<PathBuf> = self.files.lv().rows.iter().map(|r| r.path.clone()).collect();
        self.files.marks.retain(|m| paths.contains(m));
        self.files.pv_for = None;
    }

    /// The card's own folders and the places can't be renamed, moved or deleted.
    fn files_protected(&self, p: &Path) -> bool {
        let root = self.files_root();
        root.as_deref() == Some(p)
            || root.as_deref().is_some_and(|r| p.parent() == Some(r))
            || self.files_usb_dir().as_deref() == Some(p)
            || std::fs::canonicalize(&self.emu.system).is_ok_and(|b| b == p)
    }

    /// The system folder opens read-only.
    fn files_read_only(&self, p: &Path) -> bool {
        self.files_root().is_some_and(|r| p.starts_with(r.join("system")))
    }

    fn files_enter(&mut self, row: &Row) {
        let rows = self.files_list(&row.path);
        let f = &mut self.files;
        f.levels.push(Level {
            dir: Some(row.path.clone()),
            title: row.name.clone(),
            rows,
            focus: 0,
            places: 0,
        });
        f.marks.clear();
        f.scroll.jump(0.0);
        f.slide.jump(64.0);
        f.slide.set(0.0);
        f.pv_for = None;
        self.ring_snap = true;
    }

    fn files_up(&mut self) {
        if self.files.levels.len() <= 1 {
            self.files_leave();
            return;
        }
        let came = self.files.levels.pop().and_then(|l| l.dir);
        self.files_refresh();
        let f = &mut self.files;
        if let Some(c) = came {
            if let Some(i) = f.lv().rows.iter().position(|r| r.path == c) {
                f.lv_mut().focus = i;
            }
        }
        f.marks.clear();
        f.slide.jump(-64.0);
        f.slide.set(0.0);
        let t = self.files_scroll_for(self.files.lv().focus, 0.0);
        self.files.scroll.jump(t);
        self.ring_snap = true;
    }

    /// B at the top: back to Settings. The library is scanned again if games changed.
    fn files_leave(&mut self) {
        self.files.player = None;
        self.files.view = None;
        self.go(Screen::Settings);
    }

    /// Called as Files is left for anywhere but a game's page.
    pub(super) fn files_left(&mut self) {
        self.files.player = None;
        self.files.player_for = None;
        if self.files.dirty && self.play.game.is_none() {
            self.files.dirty = false;
            self.library_reload();
        }
    }

    fn files_row_rect(&self, i: usize, scroll: f32) -> RR {
        let l = self.files.lv();
        let gap = if l.dir.is_none() && i >= l.places && l.places > 0 {
            24.0
        } else {
            0.0
        };
        RR::new(
            LIST_X,
            LIST_Y + i as f32 * (ROW_H + GAP) + gap - scroll,
            LIST_W,
            ROW_H,
            28.0,
        )
    }

    /// The scroll that keeps row `f` and the one under it whole.
    fn files_scroll_for(&self, f: usize, cur: f32) -> f32 {
        let n = self.files.lv().rows.len();
        if n == 0 {
            return 0.0;
        }
        let lo = self.files_row_rect(f, 0.0).y;
        let next = self.files_row_rect((f + 1).min(n - 1), 0.0);
        let hi = next.y + next.h;
        let mut s = cur;
        if hi - s > LIST_END {
            s = hi - LIST_END;
        }
        if lo - s < LIST_Y {
            s = lo - LIST_Y;
        }
        s.max(0.0)
    }

    fn files_focus(&mut self, i: usize) {
        self.files.lv_mut().focus = i;
        let t = self.files_scroll_for(i, self.files.scroll.target);
        self.files.scroll.set(t);
        self.moved();
    }

    pub(super) fn files_press(&mut self, p: Press) {
        if self.files.view.is_some() {
            self.files_view_press(p);
            return;
        }
        if self.files.dialog.is_some() {
            self.files_dialog_press(p);
            return;
        }
        if self.files.panel.is_some() {
            self.files_panel_press(p);
            return;
        }
        let (n, f) = (self.files.lv().rows.len(), self.files.lv().focus);
        let top = self.files.lv().dir.is_none();
        match p.b {
            Button::Up | Button::Down => {
                let next = if p.b == Button::Up {
                    f.checked_sub(1)
                } else {
                    Some(f + 1).filter(|&i| i < n)
                };
                match next {
                    Some(i) => self.files_focus(i),
                    None if !p.repeat => self.bump(p.b),
                    None => {}
                }
            }
            Button::L1 | Button::R1 if n > 0 => {
                let page = ((LIST_END - LIST_Y) / (ROW_H + GAP)) as usize;
                let i = if p.b == Button::L1 {
                    f.saturating_sub(page)
                } else {
                    (f + page).min(n - 1)
                };
                if i == f {
                    if !p.repeat {
                        self.bump(if p.b == Button::L1 { Button::Up } else { Button::Down });
                    }
                } else {
                    self.files_focus(i);
                }
            }
            Button::A | Button::Right if !p.repeat => {
                if let Some(row) = self.files.focused().cloned() {
                    self.files_activate(&row, p.b == Button::A);
                } else if p.b == Button::Right {
                    self.bump(p.b);
                }
            }
            Button::B | Button::Left if !p.repeat => self.files_up(),
            Button::Y if !p.repeat && !top => {
                if let Some(row) = self.files.focused().cloned() {
                    let m = &mut self.files.marks;
                    match m.iter().position(|x| *x == row.path) {
                        Some(i) => {
                            m.remove(i);
                        }
                        None => m.push(row.path),
                    }
                }
            }
            Button::X if !p.repeat => self.files_panel_open(),
            Button::Start if !p.repeat && self.files.clip.is_some() => self.files_paste(None),
            Button::Select if !p.repeat && self.files.clip.is_some() => {
                self.files.clip = None;
            }
            _ => {}
        }
    }

    fn files_activate(&mut self, row: &Row, a: bool) {
        if row.opens() {
            self.files_enter(row);
            return;
        }
        if !a {
            self.bump(Button::Right);
            return;
        }
        match row.kind {
            RowKind::File(Kind::Game) if row.game.is_some() => {
                if self.files.dirty {
                    self.files.dirty = false;
                    self.library_reload();
                    self.files_refresh();
                }
                let g = self
                    .files
                    .focused()
                    .filter(|r| r.path == row.path)
                    .and_then(|r| r.game);
                if let Some(g) = g {
                    self.files.player = None;
                    self.files.player_for = None;
                    self.detail_open(g, super::From::Files);
                }
            }
            RowKind::File(Kind::Picture) => {
                let all: Vec<PathBuf> = self
                    .files
                    .lv()
                    .rows
                    .iter()
                    .filter(|r| r.kind == RowKind::File(Kind::Picture))
                    .map(|r| r.path.clone())
                    .collect();
                let i = all.iter().position(|p| *p == row.path).unwrap_or(0);
                self.files_view(View::Picture { all, i, still: None });
            }
            RowKind::File(Kind::Video) => {
                let player = Player::full(&row.path, W as u32, H as u32, self.audio.as_ref());
                if player.is_none() {
                    self.toast("This video can't play");
                    return;
                }
                self.files.player = None;
                self.files.player_for = None;
                self.files_view(View::Video { player, at: self.now });
            }
            RowKind::File(Kind::Text) => {
                let lines = self.files_text(&row.path);
                self.files_view(View::Text {
                    name: row.file_name(),
                    lines,
                    top: 0,
                });
            }
            _ => self.files_info(vec![row.clone()]),
        }
    }

    fn files_view(&mut self, v: View) {
        if !matches!(v, View::Text { .. }) {
            self.vis_status.set(false);
        }
        self.files.view = Some(v);
        self.ring_target = None;
    }

    fn files_view_close(&mut self) {
        self.files.view = None;
        self.vis_status.set(true);
        self.ring_snap = true;
    }

    /// A text file's lines, wrapped to the page. Only the start of a long file.
    fn files_text(&mut self, p: &Path) -> Vec<String> {
        use std::io::Read;
        let mut b = Vec::new();
        if let Ok(f) = std::fs::File::open(p) {
            let _ = f.take(128 * 1024).read_to_end(&mut b);
        }
        let s = String::from_utf8_lossy(&b).replace('\t', "    ");
        let mut out = Vec::new();
        for line in s.lines() {
            if line.trim().is_empty() {
                out.push(String::new());
            } else {
                out.extend(self.t.wrap(line, PAGE, 1600.0, 50));
            }
            if out.len() > 4000 {
                break;
            }
        }
        out
    }

    fn files_view_press(&mut self, p: Press) {
        let Some(v) = &mut self.files.view else {
            return;
        };
        match v {
            View::Picture { all, i, still } => match p.b {
                Button::Left | Button::Right => {
                    let next = if p.b == Button::Left {
                        i.checked_sub(1)
                    } else {
                        Some(*i + 1).filter(|&j| j < all.len())
                    };
                    match next {
                        Some(j) => {
                            *i = j;
                            *still = None;
                        }
                        None if !p.repeat => self.bump(p.b),
                        None => {}
                    }
                }
                Button::B | Button::A if !p.repeat => self.files_view_close(),
                _ => {}
            },
            View::Video { .. } => {
                if matches!(p.b, Button::B | Button::A) && !p.repeat {
                    self.files_view_close();
                }
            }
            View::Text { lines, top, .. } => {
                let max = lines.len().saturating_sub(20);
                match p.b {
                    Button::Up => *top = top.saturating_sub(1),
                    Button::Down => *top = (*top + 1).min(max),
                    Button::L1 => *top = top.saturating_sub(18),
                    Button::R1 => *top = (*top + 18).min(max),
                    Button::B if !p.repeat => self.files_view_close(),
                    _ => {}
                }
            }
        }
    }

    /// The rows X acts on: the marked ones, or else the focused one.
    fn files_targets(&self) -> Vec<Row> {
        let l = self.files.lv();
        let marked: Vec<Row> = l
            .rows
            .iter()
            .filter(|r| self.files.marks.contains(&r.path))
            .cloned()
            .collect();
        if !marked.is_empty() {
            return marked;
        }
        l.rows.get(l.focus).cloned().into_iter().collect()
    }

    fn files_panel_open(&mut self) {
        let rows = self.files_targets();
        let dir = self.files.lv().dir.clone();
        let mut acts = Vec::new();
        let read_only = dir.as_deref().is_some_and(|d| self.files_read_only(d));
        let fixed = rows.iter().any(|r| self.files_protected(&r.path));
        if dir.is_none() {
            // Places and shortcuts.
            if !rows.is_empty() {
                acts.push(Act::Info);
            }
            if rows.len() == 1 && rows[0].kind == RowKind::Usb {
                acts.push(Act::Eject);
            }
        } else if read_only {
            if !rows.is_empty() {
                acts.push(Act::Info);
            }
        } else {
            if !rows.is_empty() {
                acts.push(Act::Copy);
                if !fixed {
                    acts.push(Act::Move);
                }
                if rows.len() == 1 && !fixed {
                    acts.push(Act::Rename);
                }
            }
            acts.push(Act::NewFolder);
            if !rows.is_empty() {
                acts.push(Act::Info);
                if !fixed {
                    acts.push(Act::Delete);
                }
            }
        }
        if acts.is_empty() {
            self.bump(Button::Right);
            return;
        }
        let title = if rows.is_empty() {
            self.files.lv().title.clone()
        } else {
            count_of(&rows)
        };
        self.files.panel = Some(Panel {
            rows,
            title,
            acts,
            focus: 0,
        });
    }

    fn files_panel_press(&mut self, p: Press) {
        let Some(pn) = &mut self.files.panel else {
            return;
        };
        let n = pn.acts.len();
        match p.b {
            Button::Up | Button::Down => {
                let next = if p.b == Button::Up {
                    pn.focus.checked_sub(1)
                } else {
                    Some(pn.focus + 1).filter(|&i| i < n)
                };
                match next {
                    Some(i) => pn.focus = i,
                    None if !p.repeat => self.bump(p.b),
                    None => {}
                }
            }
            Button::B | Button::X if !p.repeat => self.files.panel = None,
            Button::A if !p.repeat => {
                let pn = self.files.panel.take().unwrap();
                self.files_act(pn.acts[pn.focus], pn.rows);
            }
            Button::Left | Button::Right if !p.repeat => self.bump(p.b),
            _ => {}
        }
    }

    fn files_act(&mut self, act: Act, rows: Vec<Row>) {
        match act {
            Act::Copy | Act::Move => {
                let op = if act == Act::Copy { Op::Copy } else { Op::Move };
                let what = count_of(&rows);
                self.files.clip = Some(Clip {
                    op,
                    rows: rows.iter().map(|r| r.path.clone()).collect(),
                    what,
                });
                self.files.marks.clear();
            }
            Act::Rename => {
                if let Some(r) = rows.first() {
                    self.keys_open_with(Field::Rename(r.path.clone()), r.file_name());
                }
            }
            Act::NewFolder => {
                if let Some(d) = self.files.lv().dir.clone() {
                    self.keys_open_with(Field::NewFolder(d), String::new());
                }
            }
            Act::Info => self.files_info(rows),
            Act::Delete => {
                let games: Vec<usize> = rows.iter().filter_map(|r| r.game).collect();
                let ex: Vec<PathBuf> = games.iter().flat_map(|&g| self.files_extras(g)).collect();
                let extras = (!ex.is_empty()).then(|| {
                    let saves = ex
                        .iter()
                        .filter(|p| {
                            self.m.saves_dir.as_ref().is_some_and(|s| p.starts_with(s))
                                && p.extension().is_none_or(|e| e != "png")
                        })
                        .count();
                    let total: u64 = ex.iter().map(|p| files::size(p)).sum();
                    let s = match saves {
                        1 => "1 save".to_string(),
                        n => format!("{n} saves"),
                    };
                    (true, format!("{s} · {}", bytes(total)))
                });
                let title = format!("Delete {}?", count_of(&rows));
                self.files.dialog = Some(Dialog::Delete {
                    rows,
                    title,
                    extras,
                    focus: 1,
                });
            }
            Act::Eject => {
                self.usb.eject();
                self.toast("You can take out the USB drive");
                self.files_drive_gone();
            }
        }
    }

    /// A game's saves, box art and video.
    fn files_extras(&self, g: usize) -> Vec<PathBuf> {
        let mut v = Vec::new();
        if let (Some(any), Some(stem)) = (
            self.m.save_file(g, "x"),
            self.m.games[g].path.as_ref().and_then(|p| p.file_stem()),
        ) {
            let prefix = format!("{}.", stem.to_string_lossy());
            if let Some(dir) = any.parent() {
                if let Ok(rd) = std::fs::read_dir(dir) {
                    v.extend(
                        rd.flatten()
                            .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
                            .map(|e| e.path()),
                    );
                }
            }
        }
        v.extend(self.m.cover_file(g).filter(|p| p.is_file()));
        v.extend(self.m.clip(g));
        v
    }

    fn files_info(&mut self, rows: Vec<Row>) {
        let mut facts = Vec::new();
        let title;
        if rows.len() == 1 {
            let r = &rows[0];
            title = r.name.clone();
            if r.name != r.file_name() && !r.file_name().is_empty() {
                facts.push(("Name".into(), r.file_name()));
            }
            match r.kind {
                RowKind::Card | RowKind::Usb => {
                    if let Some((free, total)) = crate::platform::storage(&r.path) {
                        facts.push(("Free".into(), crate::platform::size(free)));
                        facts.push(("Size".into(), crate::platform::size(total)));
                    }
                }
                RowKind::Shortcut(_) | RowKind::File(Kind::Folder) => {
                    facts.push(("Items".into(), files::count(&r.path).to_string()));
                    facts.push(("Size".into(), bytes(files::size(&r.path))));
                }
                RowKind::File(_) => {
                    facts.push(("Size".into(), bytes(r.size)));
                }
            }
            if r.changed.is_some() {
                facts.push(("Changed".into(), day(r.changed)));
            }
            if let Some(parent) = r.path.parent() {
                facts.push(("In".into(), self.files_where(parent)));
            }
        } else {
            title = count_of(&rows);
            let total: u64 = rows.iter().map(|r| files::size(&r.path)).sum();
            facts.push(("Size".into(), self::bytes(total)));
        }
        self.files.dialog = Some(Dialog::Info { title, facts });
    }

    /// "ORA card › games › snes".
    fn files_where(&self, p: &Path) -> String {
        let (base, name) = match (self.files_root(), self.files_usb_dir()) {
            (Some(r), _) if p.starts_with(&r) => (r, "ORA card"),
            (_, Some(u)) if p.starts_with(&u) => (u, "USB drive"),
            _ => return p.display().to_string(),
        };
        let mut s = name.to_string();
        if let Ok(rest) = p.strip_prefix(&base) {
            for c in rest.components() {
                s.push_str(" › ");
                s.push_str(&c.as_os_str().to_string_lossy());
            }
        }
        s
    }

    fn files_dialog_press(&mut self, p: Press) {
        let Some(d) = &mut self.files.dialog else {
            return;
        };
        match d {
            Dialog::Info { .. } => {
                if matches!(p.b, Button::A | Button::B) && !p.repeat {
                    self.files.dialog = None;
                }
            }
            Dialog::Clash { focus, .. } => match p.b {
                Button::Left if *focus == 1 => *focus = 0,
                Button::Right if *focus == 0 => *focus = 1,
                Button::Left | Button::Right | Button::Up | Button::Down if !p.repeat => self.bump(p.b),
                Button::B if !p.repeat => self.files.dialog = None,
                Button::A if !p.repeat => {
                    let keep = *focus == 1;
                    self.files.dialog = None;
                    self.files_paste(Some(keep));
                }
                _ => {}
            },
            Dialog::Delete { extras, focus, .. } => {
                let has = extras.is_some();
                match p.b {
                    Button::Up if *focus > 0 && has => *focus = 0,
                    Button::Down if *focus == 0 => *focus = 1,
                    Button::Left if *focus == 2 => *focus = 1,
                    Button::Right if *focus == 1 => *focus = 2,
                    Button::Up | Button::Down | Button::Left | Button::Right if !p.repeat => self.bump(p.b),
                    Button::B if !p.repeat => self.files.dialog = None,
                    Button::A if !p.repeat => match *focus {
                        0 => {
                            if let Some((on, _)) = extras {
                                *on = !*on;
                            }
                        }
                        1 => self.files.dialog = None,
                        _ => {
                            if let Some(Dialog::Delete { rows, extras, .. }) = self.files.dialog.take() {
                                self.files_delete(rows, extras.is_some_and(|e| e.0));
                            }
                        }
                    },
                    _ => {}
                }
            }
        }
    }

    fn files_delete(&mut self, rows: Vec<Row>, extras: bool) {
        let mut failed = false;
        for r in &rows {
            let res = match r.game {
                Some(g) => {
                    if extras {
                        for x in self.files_extras(g) {
                            let _ = std::fs::remove_file(x);
                        }
                    }
                    self.m.delete_files(g)
                }
                None => files::remove(&r.path),
            };
            if let Err(e) = res {
                eprintln!("ora: can't delete {}: {e}", r.path.display());
                failed = true;
            }
        }
        self.files.dirty = true;
        self.files.marks.clear();
        self.files_refresh();
        if failed {
            self.toast("Couldn't delete everything");
        } else {
            self.toast(&format!("Deleted {}", count_of(&rows)));
        }
    }

    /// Start: pastes what was picked up into the open folder. `keep` answers a clash.
    fn files_paste(&mut self, keep: Option<bool>) {
        let Some(dest) = self.files.lv().dir.clone() else {
            self.toast("Open a folder to paste into");
            return;
        };
        if self.files_read_only(&dest) {
            self.toast("This folder is read-only");
            return;
        }
        if self.files.job.is_some() {
            self.toast("Wait for the last one to finish");
            return;
        }
        let Some(clip) = &self.files.clip else {
            return;
        };
        if clip.op == Op::Move && clip.rows.iter().all(|r| r.parent() == Some(dest.as_path())) {
            self.toast("It's already here");
            return;
        }
        if clip.rows.iter().any(|r| dest.starts_with(r)) {
            self.toast("A folder can't go inside itself");
            return;
        }
        let clash = clip
            .rows
            .iter()
            .filter(|r| r.parent() != Some(dest.as_path()))
            .filter_map(|r| r.file_name())
            .filter(|n| dest.join(n).exists())
            .count();
        let keep = match keep {
            Some(k) => k,
            None if clash > 0 => {
                let title = if clash == 1 {
                    "One of these is already here".to_string()
                } else {
                    format!("{clash} of these are already here")
                };
                self.files.dialog = Some(Dialog::Clash { title, focus: 1 });
                return;
            }
            None => false,
        };
        let clip = self.files.clip.take().unwrap();
        let what = match clip.op {
            Op::Copy => format!("Copying {}", clip.what),
            Op::Move => format!("Moving {}", clip.what),
        };
        let mut dirs: Vec<PathBuf> = clip.rows.clone();
        dirs.push(dest.clone());
        self.files.job_dirs = dirs;
        self.files.job = Some(Worker::start(clip.op, clip.rows, dest, keep, what));
    }

    /// Typed on the keyboard: the new name for `p`. A game's saves, box art and video
    /// follow it.
    pub(super) fn files_rename(&mut self, p: PathBuf, name: String) {
        let name = name.trim().to_string();
        if !files::name_ok(&name) {
            self.toast("That name can't be used");
            return;
        }
        let Some(dir) = p.parent() else {
            return;
        };
        let to = dir.join(&name);
        if to == p {
            return;
        }
        if to.exists() {
            self.toast("That name is taken");
            return;
        }
        let game = self.files.lv().rows.iter().find(|r| r.path == p).and_then(|r| r.game);
        let extras = game.map(|g| self.files_extras(g)).unwrap_or_default();
        if let Err(e) = std::fs::rename(&p, &to) {
            eprintln!("ora: can't rename: {e}");
            self.toast("Couldn't rename it");
            return;
        }
        let (old, new) = (
            p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            to.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        );
        for x in extras {
            let n = x.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if let (Some(rest), Some(d)) = (n.strip_prefix(&old), x.parent()) {
                let _ = std::fs::rename(&x, d.join(format!("{new}{rest}")));
            }
        }
        self.files.dirty = true;
        self.files_refresh();
        if let Some(i) = self.files.lv().rows.iter().position(|r| r.path == to) {
            self.files_focus(i);
        }
    }

    pub(super) fn files_new_folder(&mut self, dir: PathBuf, name: String) {
        let name = name.trim().to_string();
        if !files::name_ok(&name) {
            self.toast("That name can't be used");
            return;
        }
        let p = dir.join(&name);
        if p.exists() {
            self.toast("That name is taken");
            return;
        }
        if let Err(e) = std::fs::create_dir(&p) {
            eprintln!("ora: can't make a folder: {e}");
            self.toast("Couldn't make the folder");
            return;
        }
        self.files_refresh();
        if let Some(i) = self.files.lv().rows.iter().position(|r| r.path == p) {
            self.files_focus(i);
        }
    }

    /// The USB drive went (ejected or pulled out): stop what used it, leave its folders.
    fn files_drive_gone(&mut self) {
        let Some(top) = self.files.levels.first() else {
            return;
        };
        let usb = top.rows.iter().find(|r| r.kind == RowKind::Usb).map(|r| r.path.clone());
        let Some(u) = usb else {
            return;
        };
        if self.files.job_dirs.iter().any(|d| d.starts_with(&u)) {
            if let Some(j) = &self.files.job {
                j.stop();
            }
        }
        if let Some(c) = &self.files.clip {
            if c.rows.iter().any(|r| r.starts_with(&u)) {
                self.files.clip = None;
            }
        }
        let inside = self
            .files
            .levels
            .iter()
            .position(|l| l.dir.as_deref().is_some_and(|d| d.starts_with(&u)));
        if let Some(i) = inside {
            self.files.levels.truncate(i.max(1));
            self.files.view = None;
            self.files.panel = None;
            self.files.dialog = None;
            self.vis_status.set(self.screen != Screen::Game);
        }
        if self.files.levels.len() == 1 {
            let top = self.files_top();
            let f = self.files.levels[0].focus.min(top.rows.len().saturating_sub(1));
            self.files.levels[0] = Level { focus: f, ..top };
        }
        self.ring_snap = true;
    }

    /// Every quarter second: the USB drive coming and going, and the copy's end.
    pub(super) fn files_poll(&mut self) {
        let has = self.usb.drive().is_some();
        if has != self.files.usb_was {
            self.files.usb_was = has;
            if has {
                self.toast("USB drive connected");
                if self.files.levels.len() == 1 {
                    let top = self.files_top();
                    self.files.levels[0] = top;
                }
            } else {
                self.files_drive_gone();
            }
        }
        let Some(j) = &self.files.job else {
            return;
        };
        let (_, end) = j.progress();
        let Some(end) = end else {
            return;
        };
        let op = j.op;
        let what = j.what.split_once(' ').map_or(String::new(), |x| x.1.to_string());
        self.files.job = None;
        self.files.dirty = true;
        match end {
            Ok(_) => self.toast(&format!(
                "{} {what}",
                if op == Op::Copy { "Copied" } else { "Moved" }
            )),
            Err(e) => self.toast(&e),
        }
        if self.files.view.is_none() && !self.files.levels.is_empty() {
            self.files_refresh();
        }
        // Finished after Files was left: the library catches up now.
        if !matches!(self.screen, Screen::Files | Screen::Detail) {
            self.files_left();
        }
    }

    pub(super) fn files_update(&mut self) {
        if self.files.levels.is_empty() {
            return;
        }
        self.lifts.focus(None);
        let f = self.files.lv().focus;
        // The backdrop: the focused game's art.
        if let Some(g) = self.files.focused().and_then(|r| r.game) {
            self.bd_want = Some(self.m.games[g].art);
        }
        // The preview fades in again when focus moves.
        let cur = self.files.focused().map(|r| r.path.clone());
        if cur != self.files.pv_for {
            self.files.pv_for = cur.clone();
            self.files.pv = Fade::new(0.0, 120.0, 120.0);
            self.files.pv.set(true);
            if self.files.player_for != cur {
                self.files.player = None;
                self.files.player_for = None;
            }
        }
        // A place's preview counts its space in a thread.
        if let Some(r) = self.files.focused().filter(|r| matches!(r.kind, RowKind::Card)) {
            let p = r.path.clone();
            if self.files.usage.as_ref().is_none_or(|u| u.0 != p) {
                let q = p.clone();
                self.files.usage = Some((
                    p,
                    Later::start(move || {
                        [("Games", "games"), ("Videos", "videos"), ("Box art", "art"), ("Saves", "saves")]
                            .iter()
                            .map(|(n, d)| (*n, files::size(&q.join(d))))
                            .collect()
                    }),
                ));
            }
        }
        // After resting, a game's clip or a video plays in the preview; other pictures
        // than PNGs are drawn by ffmpeg.
        if self.files.player.is_none()
            && self.files.view.is_none()
            && self.files.panel.is_none()
            && self.files.dialog.is_none()
            && self.now - self.moved_at >= CLIP_WAIT
            && !self.repeating
        {
            if let Some(r) = self.files.focused().cloned() {
                let src = match r.kind {
                    RowKind::File(Kind::Video) => Some((r.path.clone(), false)),
                    RowKind::File(Kind::Picture)
                        if !r.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) =>
                    {
                        Some((r.path.clone(), true))
                    }
                    _ => r.game.and_then(|g| self.m.clip(g)).map(|c| (c, false)),
                };
                if let Some((p, still)) = src {
                    self.files.player = if still {
                        Player::still(&p, PV_W as u32, PV_H as u32)
                    } else {
                        Player::start(&p, PV_W as u32, (PV_W * 9.0 / 16.0) as u32)
                    };
                    self.files.player_for = Some(r.path.clone());
                }
            }
        }
        // A still for a picture that isn't a PNG, full screen.
        if let Some(View::Picture { all, i, still }) = &mut self.files.view {
            let p = &all[*i];
            if still.is_none() && !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
                *still = Player::still(p, W as u32, H as u32);
            }
        }
        if let Some(View::Video { player, .. }) = &mut self.files.view {
            if player.as_mut().is_none_or(|p| p.ended()) {
                self.files_view_close();
            }
        }
        // The ring.
        if self.files.view.is_some() {
            self.ring_target = None;
        } else if let Some(d) = &self.files.dialog {
            self.ring_target = self.files_dialog_layout(d).1;
        } else if let Some(pn) = &self.files.panel {
            let (_, rects) = self.files_panel_layout(pn);
            self.ring_target = rects.get(pn.focus).copied();
        } else if self.files.lv().rows.is_empty() {
            self.ring_target = None;
        } else {
            let r = self.files_row_rect(f, self.files.scroll.target);
            self.ring_target = Some(r.moved(self.files.slide.target, 0.0));
        }
    }

    pub(super) fn files_step(&mut self, dt: f32) -> bool {
        let f = &mut self.files;
        let mut busy = f.scroll.step(dt) | f.slide.step(dt) | f.pv.step(dt);
        if let Some(p) = &mut f.player {
            p.poll(&self.g);
            busy = true;
        }
        match &mut f.view {
            Some(View::Picture { still: Some(p), .. }) => busy |= p.poll(&self.g),
            Some(View::Video { player: Some(p), .. }) => {
                p.poll(&self.g);
                busy = true;
            }
            _ => {}
        }
        busy || f.job.is_some() || (f.usage.as_ref().is_some_and(|u| u.1.get().is_none()))
    }

    /// A tap focuses the row or action under it: Some(true) if it already had the focus.
    pub(super) fn files_tap(&mut self, x: f32, y: f32) -> Option<bool> {
        if self.files.view.is_some() || self.files.dialog.is_some() || self.files.levels.is_empty() {
            return None;
        }
        if let Some(pn) = &self.files.panel {
            let (_, rects) = self.files_panel_layout(pn);
            let i = rects.iter().position(|r| r.contains(x, y))?;
            let pn = self.files.panel.as_mut()?;
            let was = pn.focus == i;
            pn.focus = i;
            return Some(was);
        }
        let n = self.files.lv().rows.len();
        let scroll = self.files.scroll.x;
        let i = (0..n).find(|&i| {
            let r = self.files_row_rect(i, scroll);
            r.contains(x, y) && r.y + r.h < H - 80.0
        })?;
        let was = self.files.lv().focus == i;
        self.files_focus(i);
        Some(was)
    }

    // Drawing.

    fn files_panel_layout(&self, pn: &Panel) -> (RR, Vec<RR>) {
        let n = pn.acts.len() as f32;
        let h = 36.0 + 48.0 + 24.0 + n * ACT_H + (n - 1.0) * 8.0 + 32.0;
        let s = RR::new(PV_X, LIST_Y, PV_W, h, 40.0);
        let rects = (0..pn.acts.len())
            .map(|i| RR::new(PV_X + 32.0, LIST_Y + 108.0 + i as f32 * (ACT_H + 8.0), PV_W - 64.0, ACT_H, 24.0))
            .collect();
        (s, rects)
    }

    /// The dialog's sheet and the focused thing's rect.
    fn files_dialog_layout(&self, d: &Dialog) -> (RR, Option<RR>) {
        let (w, x) = (880.0, 520.0);
        match d {
            Dialog::Info { facts, .. } => {
                let h = 48.0 + 52.0 + 32.0 + facts.len() as f32 * 44.0 + 32.0 + 88.0 + 48.0;
                let s = RR::new(x, (H - h) / 2.0, w, h, 48.0);
                let b = RR::new(x + 48.0, s.y + h - 48.0 - 88.0, w - 96.0, 88.0, 44.0);
                (s, Some(b))
            }
            Dialog::Clash { focus, .. } => {
                let h = 48.0 + 52.0 + 32.0 + 88.0 + 48.0;
                let s = RR::new(x, (H - h) / 2.0, w, h, 48.0);
                let bw = (w - 96.0 - 24.0) / 2.0;
                let b = RR::new(x + 48.0 + *focus as f32 * (bw + 24.0), s.y + h - 48.0 - 88.0, bw, 88.0, 44.0);
                (s, Some(b))
            }
            Dialog::Delete { extras, focus, .. } => {
                let sw = if extras.is_some() { 104.0 + 32.0 } else { 0.0 };
                let h = 48.0 + 127.0 + 32.0 + sw + 88.0 + 48.0;
                let s = RR::new(x, 252.0, w, h, 48.0);
                let bw = (w - 96.0 - 24.0) / 2.0;
                let by = s.y + h - 48.0 - 88.0;
                let r = match focus {
                    0 => RR::new(x + 48.0, s.y + 48.0 + 127.0 + 32.0, w - 96.0, 104.0, 28.0),
                    1 => RR::new(x + 48.0, by, bw, 88.0, 44.0),
                    _ => RR::new(x + 48.0 + bw + 24.0, by, bw, 88.0, 44.0),
                };
                (s, Some(r))
            }
        }
    }

    pub(super) fn files_draw(&mut self) {
        if self.files.levels.is_empty() {
            return;
        }
        let base = self.g.alpha;
        if let Some(v) = self.files.view.take() {
            self.files_view_draw(&v);
            self.files.view = Some(v);
            return;
        }
        let covered = self.files.panel.is_some() || self.files.dialog.is_some();
        let dim = if covered { 0.4 } else { 1.0 };
        self.g.alpha = base * dim;
        // Title or breadcrumb.
        if self.files.levels.len() == 1 {
            self.t.draw(&mut self.g, "Files", text::TITLE_M, EDGE, 44.0, white(1.0));
        } else {
            self.files_crumb();
        }
        self.files_rows();
        if self.files.panel.is_none() {
            self.files_preview();
        }
        if let Some(pn) = self.files.panel.take() {
            self.g.alpha = base;
            self.files_panel_draw(&pn);
            self.files.panel = Some(pn);
        }
        if let Some(d) = self.files.dialog.take() {
            self.g.alpha = base;
            self.files_dialog_draw(&d);
            self.files.dialog = Some(d);
        }
        self.g.alpha = base;
        if !self.ov_open {
            self.draw_ring_now();
        }
        self.files_pill();
        self.files_progress();
        self.files_hints();
        self.g.alpha = base;
    }

    fn files_crumb(&mut self) {
        let parts: Vec<String> = self.files.levels[1..].iter().map(|l| l.title.clone()).collect();
        let n = parts.len();
        // Leave out earlier levels that don't fit.
        let mut first = 0;
        loop {
            let w = self.files_crumb_w(&parts[first..], first > 0);
            if w <= LIST_W || first + 1 >= n {
                break;
            }
            first += 1;
        }
        let shown = &parts[first..];
        let w = self.files_crumb_w(shown, first > 0);
        let r = RR::new(EDGE, 40.0, w, 64.0, 32.0);
        self.glass(r, false);
        let mut x = r.x + 32.0;
        let y = r.y + 12.0;
        if first > 0 {
            x += self.t.draw(&mut self.g, "…", CRUMB, x, y, white(0.72));
            self.icon(Icon::Chevron, x + 4.0, r.cy() - 12.0, 24.0, white(0.72));
            x += 32.0;
        }
        for (i, p) in shown.iter().enumerate() {
            let last = i + 1 == shown.len();
            let (st, c) = if last { (CRUMB_LAST, white(1.0)) } else { (CRUMB, white(0.72)) };
            x += self.t.draw(&mut self.g, p, st, x, y, c);
            if !last {
                self.icon(Icon::Chevron, x + 4.0, r.cy() - 12.0, 24.0, white(0.72));
                x += 32.0;
            }
        }
    }

    fn files_crumb_w(&mut self, parts: &[String], cut: bool) -> f32 {
        let mut w = 64.0;
        if cut {
            w += self.t.measure("…", CRUMB) + 32.0;
        }
        for (i, p) in parts.iter().enumerate() {
            let last = i + 1 == parts.len();
            w += self.t.measure(p, if last { CRUMB_LAST } else { CRUMB });
            if !last {
                w += 32.0;
            }
        }
        w
    }

    fn files_rows(&mut self) {
        let base = self.g.alpha;
        let l = self.files.lv();
        let (rows, focus) = (l.rows.clone(), l.focus);
        if rows.is_empty() {
            self.t.draw_center(
                &mut self.g,
                "Nothing here",
                text::LABEL,
                LIST_X + LIST_W / 2.0,
                LIST_Y + 260.0,
                white(0.72),
            );
            return;
        }
        let scroll = self.files.scroll.x;
        let slide = self.files.slide.x;
        let selecting = !self.files.marks.is_empty();
        let covered = self.files.panel.is_some() || self.files.dialog.is_some();
        let k = 1.0 - (slide.abs() / 64.0) * 0.6;
        for (i, row) in rows.iter().enumerate() {
            let mut r = self.files_row_rect(i, scroll).moved(slide, 0.0);
            // Rows fade out at the bottom and the top.
            let a = ((H - 40.0 - (r.y + r.h)) / 100.0).clamp(0.0, 1.0)
                * ((r.y - (LIST_Y - ROW_H)) / ROW_H).clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            self.g.alpha = base * a * k;
            let on = i == focus && !covered;
            if on {
                r = r.moved(self.bump_x.x, self.bump_y.x);
                self.glass(r, true);
            }
            let marked = self.files.marks.contains(&row.path);
            if marked {
                self.g.fill_rr(r, white(0.10));
            }
            let ix = r.x + 32.0;
            if selecting {
                let m = RR::new(ix, r.cy() - 20.0, 40.0, 40.0, 20.0);
                if marked {
                    self.g.fill_rr(m, white(1.0));
                    self.icon(Icon::Check, ix + 8.0, r.cy() - 12.0, 24.0, black(1.0));
                } else {
                    self.g.stroke_rr(m, -3.0, 0.0, &|_, _| white(0.5));
                }
            } else {
                let icon = match row.kind {
                    RowKind::Card => Icon::Cartridge,
                    RowKind::Usb => Icon::Usb,
                    RowKind::Shortcut(i) => i,
                    RowKind::File(k) => match k {
                        Kind::Folder => Icon::Folder,
                        Kind::Game => Icon::Game,
                        Kind::Picture => Icon::Picture,
                        Kind::Video => Icon::Film,
                        Kind::Text | Kind::Other => Icon::Doc,
                    },
                };
                self.icon(icon, ix, r.cy() - 20.0, 40.0, white(1.0));
            }
            let mw = self.t.measure(&row.meta, SMALL);
            let right = r.x + r.w - 32.0;
            self.t.draw_right(&mut self.g, &row.meta, SMALL, right, r.cy() - 17.0, white(0.72));
            let nx = ix + 40.0 + 28.0;
            let nw = right - mw - 28.0 - nx;
            let name = self.t.ellipsize(&row.name, NAME, nw);
            self.t.draw(&mut self.g, &name, NAME, nx, r.cy() - 20.0, white(1.0));
        }
        self.g.alpha = base;
    }

    /// The focused row's picture, title, file name and facts.
    fn files_preview(&mut self) {
        let Some(row) = self.files.focused().cloned() else {
            return;
        };
        let base = self.g.alpha;
        self.g.alpha = base * self.files.pv.eased();
        let now = self.now;
        let x = PV_X;
        let mut y = LIST_Y;
        // The picture.
        let playing = self.files.player.as_ref().and_then(|p| p.frame()).is_some()
            && self.files.player_for.as_ref() == Some(&row.path);
        let is_png = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
        if playing {
            let still = row.kind == RowKind::File(Kind::Picture);
            let h = if still { PV_H } else { (PV_W * 9.0 / 16.0).round() };
            let r = RR::new(x, y, PV_W, h, 24.0);
            if !still {
                self.g.shadow(r, 24.0, 56.0, 0.4);
            }
            if let Some(t) = self.files.player.as_ref().and_then(|p| p.frame()) {
                self.g.tex_rr(t, r, [0.0, 0.0, 1.0, 1.0], white(1.0));
            }
            y += h;
        } else if let Some(g) = row.game {
            let game = &self.m.games[g];
            let shape = self.m.consoles[game.console].shape.size();
            let a = game.aspect.unwrap_or(shape.0 / shape.1);
            let (w, h) = if a >= PV_W / PV_H { (PV_W, PV_W / a) } else { (PV_H * a, PV_H) };
            let r = RR::new(x, y, w.round(), h.round(), 24.0);
            self.g.shadow(r, 24.0, 56.0, 0.4);
            let art = game.art;
            match self.a.art(art, r.w as u32, r.h as u32, now) {
                Some((t, f)) => {
                    if f < 1.0 {
                        self.g.fill_rr(r, white(0.08));
                    }
                    self.g.tex_rr(t, r, [0.0, 0.0, 1.0, 1.0], white(f));
                }
                None => self.g.fill_rr(r, white(0.08)),
            }
            y += r.h;
        } else if row.kind == RowKind::File(Kind::Picture) && is_png(&row.path) {
            let a = crate::model::png_aspect(&row.path).unwrap_or(4.0 / 3.0);
            let (w, h) = if a >= PV_W / PV_H { (PV_W, PV_W / a) } else { (PV_H * a, PV_H) };
            let r = RR::new(x, y, w.round(), h.round(), 24.0);
            match self.a.shot(&row.path, r.w as u32, r.h as u32, now) {
                Some((t, f)) => self.g.tex_rr(t, r, [0.0, 0.0, 1.0, 1.0], white(f)),
                None => self.g.fill_rr(r, white(0.08)),
            }
            y += r.h;
        } else {
            let r = RR::new(x, y, PV_W, 360.0, 32.0);
            self.g.shadow(r, 24.0, 56.0, 0.36);
            self.g.fill_rr_v(r, &|t| {
                let (a, b) = ([0x1C, 0x2A, 0x33], [0x0D, 0x18, 0x20]);
                let m = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t) / 255.0;
                [m(0), m(1), m(2), 1.0]
            });
            let icon = match row.kind {
                RowKind::Card => Icon::Cartridge,
                RowKind::Usb => Icon::Usb,
                RowKind::Shortcut(i) => i,
                RowKind::File(Kind::Folder) => Icon::Folder,
                RowKind::File(Kind::Video) => Icon::Film,
                RowKind::File(Kind::Picture) => Icon::Picture,
                RowKind::File(Kind::Game) => Icon::Game,
                RowKind::File(_) => Icon::Doc,
            };
            self.icon(icon, r.cx() - 80.0, r.cy() - 80.0, 160.0, white(0.9));
            y += r.h;
        }
        // Title and file name.
        y += 32.0;
        let title = self.t.ellipsize(&row.name, text::TITLE_S, PV_W);
        self.t.draw(&mut self.g, &title, text::TITLE_S, x, y, white(1.0));
        y += 48.0 + 4.0;
        let sub = match row.kind {
            RowKind::Card | RowKind::Usb => crate::platform::storage(&row.path)
                .map(|(f, t)| {
                    format!(
                        "{} of {} used",
                        crate::platform::size(t.saturating_sub(f)),
                        crate::platform::size(t)
                    )
                })
                .unwrap_or_default(),
            _ if row.file_name() == row.name => String::new(),
            _ => row.file_name(),
        };
        let sub = self.t.ellipsize(&sub, SMALL, PV_W);
        self.t.draw(&mut self.g, &sub, SMALL, x, y, white(0.72));
        y += 34.0;
        // A place: its space, as a bar.
        let mut facts: Vec<(String, String)> = Vec::new();
        if matches!(row.kind, RowKind::Card | RowKind::Usb) {
            if let Some((f, t)) = crate::platform::storage(&row.path) {
                y += 24.0;
                let track = RR::new(x, y, PV_W, 16.0, 8.0);
                self.g.fill_rr(track, white(0.14));
                self.g.bar_fill(track, 1.0 - f as f32 / t.max(1) as f32, white(1.0));
                y += 16.0;
            }
            if row.kind == RowKind::Card {
                if let Some((p, l)) = &self.files.usage {
                    if *p == row.path {
                        if let Some(v) = l.get() {
                            facts = v
                                .iter()
                                .map(|(n, b)| (n.to_string(), bytes(*b)))
                                .collect();
                        }
                    }
                }
            }
        } else {
            match row.kind {
                RowKind::Shortcut(_) | RowKind::File(Kind::Folder) => {
                    facts.push(("Items".into(), row.meta.clone()));
                }
                _ => facts.push(("Size".into(), bytes(row.size))),
            }
            if row.changed.is_some() {
                facts.push(("Changed".into(), day(row.changed)));
            }
            if let Some(g) = row.game {
                let n = self.m.saves_newest(g).len() + usize::from(self.m.games[g].resume);
                facts.push(("Saves".into(), n.to_string()));
                let v = if self.m.clip(g).is_some() { "Yes" } else { "No" };
                facts.push(("Video".into(), v.into()));
            }
        }
        y += 24.0;
        let cw = (PV_W - 32.0) / 2.0;
        for (i, (k, v)) in facts.iter().enumerate() {
            let fx = x + (i % 2) as f32 * (cw + 32.0);
            let fy = y + (i / 2) as f32 * 42.0;
            self.t.draw(&mut self.g, k, SMALL, fx, fy, white(0.72));
            self.t.draw_right(&mut self.g, v, SMALL_B, fx + cw, fy, white(1.0));
        }
        self.g.alpha = base;
    }

    fn files_panel_draw(&mut self, pn: &Panel) {
        let (s, rects) = self.files_panel_layout(pn);
        self.sheet(s);
        let title = self.t.ellipsize(&pn.title, text::TITLE_S, PV_W - 120.0);
        self.t.draw(&mut self.g, &title, text::TITLE_S, s.x + 60.0, s.y + 36.0, white(1.0));
        for (i, act) in pn.acts.iter().enumerate() {
            let mut r = rects[i];
            if i == pn.focus {
                r = r.moved(self.bump_x.x, self.bump_y.x);
                self.glass(r, true);
            }
            let c = if *act == Act::Delete { hex(CORAL_TEXT, 1.0) } else { white(1.0) };
            self.icon(act.icon(), r.x + 28.0, r.cy() - 18.0, 36.0, c);
            self.t.draw(&mut self.g, act.label(), NAME, r.x + 28.0 + 36.0 + 24.0, r.cy() - 20.0, c);
        }
    }

    fn files_button(&mut self, r: RR, label: &str, on: bool, c: crate::gfx::Col) {
        let r = if on { r.moved(self.bump_x.x, self.bump_y.x) } else { r };
        if on {
            self.glass(r, true);
        } else {
            self.g.fill_rr(r, white(0.08));
        }
        self.t.draw_center(&mut self.g, label, BTN, r.cx(), r.cy() - 20.0, c);
    }

    fn files_dialog_draw(&mut self, d: &Dialog) {
        let (s, _) = self.files_dialog_layout(d);
        self.sheet(s);
        let x = s.x + 48.0;
        match d {
            Dialog::Info { title, facts } => {
                let t = self.t.ellipsize(title, DLG_TITLE, s.w - 96.0);
                self.t.draw(&mut self.g, &t, DLG_TITLE, x, s.y + 48.0, white(1.0));
                let mut y = s.y + 48.0 + 52.0 + 32.0;
                for (k, v) in facts {
                    self.t.draw(&mut self.g, k, SMALL, x, y, white(0.72));
                    let v = self.t.ellipsize(v, SMALL_B, s.w - 96.0 - 160.0);
                    self.t.draw_right(&mut self.g, &v, SMALL_B, s.x + s.w - 48.0, y, white(1.0));
                    y += 44.0;
                }
                let b = RR::new(x, s.y + s.h - 48.0 - 88.0, s.w - 96.0, 88.0, 44.0);
                self.files_button(b, "Done", true, white(1.0));
            }
            Dialog::Clash { title, focus } => {
                let t = self.t.ellipsize(title, DLG_TITLE, s.w - 96.0);
                self.t.draw(&mut self.g, &t, DLG_TITLE, x, s.y + 48.0, white(1.0));
                let bw = (s.w - 96.0 - 24.0) / 2.0;
                let by = s.y + s.h - 48.0 - 88.0;
                self.files_button(RR::new(x, by, bw, 88.0, 44.0), "Replace", *focus == 0, white(1.0));
                self.files_button(RR::new(x + bw + 24.0, by, bw, 88.0, 44.0), "Keep both", *focus == 1, white(1.0));
            }
            Dialog::Delete { rows, title, extras, focus } => {
                let mut tx = x;
                if let Some(g) = rows.first().and_then(|r| r.game).filter(|_| rows.len() == 1) {
                    let game = &self.m.games[g];
                    let shape = self.m.consoles[game.console].shape.size();
                    let a = game.aspect.unwrap_or(shape.0 / shape.1);
                    let (w, h) = if a >= 176.0 / 127.0 { (176.0, 176.0 / a) } else { (127.0 * a, 127.0) };
                    let r = RR::new(x, s.y + 48.0 + (127.0 - h) / 2.0, w.round(), h.round(), 14.0);
                    let art = game.art;
                    if let Some((t, f)) = self.a.art(art, r.w as u32, r.h as u32, self.now) {
                        self.g.tex_rr(t, r, [0.0, 0.0, 1.0, 1.0], white(f));
                    }
                    tx = x + 176.0 + 32.0;
                }
                let lines = self.t.wrap(title, DLG_TITLE, s.x + s.w - 48.0 - tx, 2);
                let top = s.y + 48.0 + if lines.len() > 1 { 0.0 } else { 22.0 };
                for (i, l) in lines.iter().enumerate() {
                    self.t.draw(&mut self.g, l, DLG_TITLE, tx, top + i as f32 * 52.0, white(1.0));
                }
                let below = top + lines.len() as f32 * 52.0 + 6.0;
                self.t.draw(&mut self.g, "It can't be undone.", SMALL, tx, below, white(0.72));
                if let Some((on, sub)) = extras {
                    let mut r = RR::new(x, s.y + 48.0 + 127.0 + 32.0, s.w - 96.0, 104.0, 28.0);
                    if *focus == 0 {
                        r = r.moved(self.bump_x.x, self.bump_y.x);
                        self.glass(r, true);
                    } else {
                        self.g.fill_rr(r, white(0.06));
                    }
                    self.t.draw(&mut self.g, "Saves, box art and video too", SWITCH_L, r.x + 32.0, r.y + 16.0, white(1.0));
                    self.t.draw(&mut self.g, sub, SUB, r.x + 32.0, r.y + 56.0, white(0.72));
                    let sw = RR::new(r.x + r.w - 32.0 - 92.0, r.cy() - 28.0, 92.0, 56.0, 28.0);
                    self.g.fill_rr(sw, if *on { hex(0xFFB547, 1.0) } else { white(0.2) });
                    let kx = if *on { sw.x + 40.0 } else { sw.x + 4.0 };
                    self.g.fill_rr(RR::new(kx, sw.y + 4.0, 48.0, 48.0, 24.0), white(1.0));
                }
                let bw = (s.w - 96.0 - 24.0) / 2.0;
                let by = s.y + s.h - 48.0 - 88.0;
                self.files_button(RR::new(x, by, bw, 88.0, 44.0), "Cancel", *focus == 1, white(1.0));
                self.files_button(RR::new(x + bw + 24.0, by, bw, 88.0, 44.0), "Delete", *focus == 2, hex(CORAL_TEXT, 1.0));
            }
        }
    }

    /// "Moving 2 games", bottom left, while something is picked up.
    fn files_pill(&mut self) {
        let Some(c) = &self.files.clip else {
            return;
        };
        let (icon, label) = match c.op {
            Op::Copy => (Icon::Copy, format!("Copying {}", c.what)),
            Op::Move => (Icon::Move, format!("Moving {}", c.what)),
        };
        let label = self.t.ellipsize(&label, text::LABEL, 640.0);
        let w = 20.0 + 32.0 + 16.0 + self.t.measure(&label, text::LABEL) + 28.0;
        let r = RR::new(EDGE, H - 28.0 - HINT_H, w, HINT_H, 32.0);
        self.glass(r, false);
        self.icon(icon, r.x + 20.0, r.cy() - 16.0, 32.0, white(1.0));
        self.t.draw(&mut self.g, &label, text::LABEL, r.x + 68.0, r.y + 12.0, white(1.0));
    }

    /// The copy's progress, top center.
    fn files_progress(&mut self) {
        let Some(j) = &self.files.job else {
            return;
        };
        let (f, _) = j.progress();
        let what = j.what.clone();
        let tw = self.t.measure(&what, text::LABEL);
        let w = (tw + 64.0).max(440.0);
        let r = RR::new((W - w) / 2.0, 40.0, w, 88.0, 32.0);
        self.glass(r, false);
        self.t.draw_center(&mut self.g, &what, text::LABEL, r.cx(), r.y + 10.0, white(1.0));
        let track = RR::new(r.x + 32.0, r.y + 62.0, r.w - 64.0, 8.0, 4.0);
        self.g.fill_rr(track, white(0.18));
        self.g.bar_fill(track, f, white(1.0));
    }

    fn files_hints(&mut self) {
        match &self.files.dialog {
            Some(Dialog::Info { .. }) => {
                self.hints(&[("A", "Done")]);
                return;
            }
            Some(_) => {
                self.hints(&[("B", "Cancel"), ("A", "Choose")]);
                return;
            }
            None => {}
        }
        if self.files.panel.is_some() {
            self.hints(&[("B", "Close"), ("A", "Choose")]);
            return;
        }
        let top = self.files.levels.len() == 1;
        let marks = self.files.marks.len();
        let sel = format!("{marks} selected");
        let mut h: Vec<(&str, &str)> = Vec::new();
        if self.files.clip.is_some() {
            h.push(("START", "Paste here"));
            h.push(("SELECT", "Cancel"));
            h.push(("B", "Back"));
        } else {
            if !top && self.files.focused().is_some() {
                h.push(("Y", if marks > 0 { sel.as_str() } else { "Select" }));
            }
            h.push(("X", "Options"));
            h.push(("B", "Back"));
            if self.files.focused().is_some() {
                h.push(("A", "Open"));
            }
        }
        self.hints(&h);
    }

    fn files_view_draw(&mut self, v: &View) {
        let base = self.g.alpha;
        if !matches!(v, View::Text { .. }) {
            self.g.fill_rr(RR::new(-10.0, -10.0, W + 20.0, H + 20.0, 0.0), black(1.0));
        }
        match v {
            View::Picture { all, i, still } => {
                let p = &all[*i];
                if let Some(t) = still.as_ref().and_then(|s| s.frame()) {
                    self.g.tex_quad(t, 0.0, 0.0, W, H, white(1.0));
                } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
                    let a = crate::model::png_aspect(p).unwrap_or(16.0 / 9.0);
                    let (w, h) = if a >= W / H { (W, W / a) } else { (H * a, H) };
                    let (w, h) = (w.round(), h.round());
                    let now = self.now;
                    if let Some((t, f)) = self.a.shot(p, w as u32, h as u32, now) {
                        self.g.tex_quad(t, (W - w) / 2.0, (H - h) / 2.0, w, h, white(f));
                    }
                }
                let x = self.bump_x.x;
                if x.abs() > 0.5 {
                    // Nothing more that way: the edge glows a little.
                    let cx = if x < 0.0 { 0.0 } else { W };
                    self.g.glow(cx, H / 2.0, 120.0, 400.0, white(0.06));
                }
                if all.len() > 1 {
                    self.hints(&[(LR, "Next"), ("B", "Back")]);
                } else {
                    self.hints(&[("B", "Back")]);
                }
            }
            View::Video { player, at } => {
                if let Some(t) = player.as_ref().and_then(|p| p.frame()) {
                    self.g.tex_quad(t, 0.0, 0.0, W, H, white(1.0));
                }
                let shown = self.now - *at;
                if shown < Duration::from_millis(2500) {
                    let k = 1.0 - ((shown.as_secs_f32() - 2.0) / 0.5).clamp(0.0, 1.0);
                    self.g.alpha = base * k;
                    self.hints(&[("B", "Back")]);
                    self.g.alpha = base;
                }
            }
            View::Text { name, lines, top } => {
                self.files_crumb_text(name);
                let s = RR::new(EDGE, 152.0, W - 2.0 * EDGE, 816.0, 40.0);
                self.sheet(s);
                let mut y = s.y + 40.0;
                for l in lines.iter().skip(*top).take(20) {
                    self.t.draw(&mut self.g, l, PAGE, s.x + 48.0, y, white(0.92));
                    y += 38.0;
                }
                if lines.is_empty() {
                    self.t.draw_center(&mut self.g, "Nothing here", text::LABEL, s.cx(), s.cy() - 20.0, white(0.72));
                }
                self.hints(&[("B", "Back")]);
            }
        }
        self.g.alpha = base;
    }

    /// The breadcrumb with a file's name after the folder's.
    fn files_crumb_text(&mut self, name: &str) {
        let folder = self.files.lv().title.clone();
        let parts = [folder, name.to_string()];
        let w = self.files_crumb_w(&parts, false);
        let r = RR::new(EDGE, 40.0, w, 64.0, 32.0);
        self.glass(r, false);
        let mut x = r.x + 32.0;
        x += self.t.draw(&mut self.g, &parts[0], CRUMB, x, r.y + 12.0, white(0.72));
        self.icon(Icon::Chevron, x + 4.0, r.cy() - 12.0, 24.0, white(0.72));
        x += 32.0;
        self.t.draw(&mut self.g, &parts[1], CRUMB_LAST, x, r.y + 12.0, white(1.0));
    }
}
