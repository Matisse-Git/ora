//! ora's screens. One `App` owns the renderer, the library and every screen's state;
//! each screen adds its own `impl App` block in its file.

mod bluetooth;
mod cards;
mod clips;
mod covers;
mod detail;
mod files;
mod home;
mod addgames;
mod keys;
mod library;
mod overlay;
mod play;
mod settings;
mod splash;
mod touch;

pub use touch::{to_frame, TouchEv};

use crate::anim::{Fade, RectSpring, Spring, BOUNCE, SNAP};
use crate::art::{ArtSpec, Icon, Kind as ArtKind};
use crate::assets::Assets;
use crate::gfx::{black, hex, white, Col, Gfx, H, RR, W};
use crate::input::{Button, Press};
use crate::model::{Model, Sort};
use crate::platform::{self, Battery};
use crate::store::Conf;
use crate::text::{self, Text};
use crate::wifi::{self, Wifi};
use cards::Id;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub use detail::DetailState;
pub use home::HomeState;
pub use library::LibState;
use overlay::Overlay;
use play::PlayState;
use settings::SettingsState;
use splash::Splash;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Home,
    Library,
    Detail,
    Settings,
    /// A running game.
    Game,
    /// The quick menu over a paused game.
    Quick,
    /// Settings › Storage › Files.
    Files,
}

/// Where a screen was opened from, so B returns there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum From {
    Home,
    Library,
    Quick,
    Files,
}

/// The backdrop when there is no game to show: the deep blue of the default art.
const DEFAULT_BACKDROP: ArtSpec = ArtSpec::new(ArtKind::Star);

/// Lift springs for focusable things, keyed by an id each screen makes up.
#[derive(Default)]
pub struct Lifts {
    map: HashMap<u32, Spring>,
}

impl Lifts {
    pub fn focus(&mut self, id: Option<u32>) {
        for (k, s) in self.map.iter_mut() {
            s.set(if Some(*k) == id { 1.0 } else { 0.0 });
        }
        if let Some(id) = id {
            self.map
                .entry(id)
                .or_insert_with(|| Spring::unit(0.0, SNAP))
                .set(1.0);
        }
    }

    pub fn get(&self, id: u32) -> f32 {
        self.map.get(&id).map_or(0.0, |s| s.x)
    }

    fn step(&mut self, dt: f32) -> bool {
        let mut any = false;
        for s in self.map.values_mut() {
            any |= s.step(dt);
        }
        self.map.retain(|_, s| !(s.target == 0.0 && s.at_rest()));
        any
    }
}

pub struct App {
    pub g: Gfx,
    pub t: Text,
    pub a: Assets,
    pub m: Model,
    /// Reduce transparency: solid surfaces on true black, no blur. Saved with the settings.
    pub saver: bool,
    pub screen: Screen,
    /// Set by Power → Turn off or Restart; the main loop exits and does it.
    pub quit: bool,
    pub restart: bool,
    now: Instant,
    started: Instant,
    vis_home: Fade,
    vis_lib: Fade,
    vis_detail: Fade,
    vis_settings: Fade,
    vis_play: Fade,
    vis_files: Fade,
    vis_status: Fade,
    // Backdrop: the focused game's art, blurred. Cross-fades once focus rests.
    bd_cur: Option<ArtSpec>,
    bd_prev: Option<ArtSpec>,
    bd_want: Option<ArtSpec>,
    bd_mix: Fade,
    /// When focus last moved; the backdrop and hero wait 150 ms after it.
    moved_at: Instant,
    repeating: bool,
    ring: RectSpring,
    ring_target: Option<RR>,
    ring_snap: bool,
    bump_x: Spring,
    bump_y: Spring,
    lifts: Lifts,
    home: HomeState,
    lib: LibState,
    detail: DetailState,
    settings: SettingsState,
    play: PlayState,
    files: files::FilesState,
    /// A USB drive in the USB-C port.
    usb: crate::usb::Usb,
    /// A sheet or dialog over the screen. Only one at a time.
    ov: Option<Overlay>,
    ov_open: bool,
    ov_vis: Fade,
    splash: Option<Splash>,
    /// Asleep: the screen is black until any button.
    sleeping: bool,
    sleep_fade: Fade,
    /// The machine was suspended in this sleep (once the screen faded out).
    suspended: bool,
    /// The last button or stick movement, for dimming and sleeping.
    last_input: Instant,
    dimmed: bool,
    /// Volume or brightness changed with the keys: what, the level, and when.
    hud: Option<(Icon, u8, Instant)>,
    hud_fade: Fade,
    /// A made-up battery level (F4), for trying the low battery dialog.
    battery_sim: Option<u8>,
    /// The low battery dialog was closed; it won't come back this discharge.
    battery_asked: bool,
    /// Rescanning an empty library.
    scan: Option<Instant>,
    /// Multiplies the hint bar while a sheet covers the screen that drew it.
    hint_k: f32,
    toast: Option<(String, Instant)>,
    toast_prev: Option<String>,
    toast_fade: Fade,
    clock: String,
    battery: Battery,
    last_poll: Instant,
    /// Saved settings, and when they last changed (they are written a second later).
    conf: Conf,
    conf_dirty: Option<Instant>,
    wifi: Wifi,
    /// The Wi-Fi thread's state, copied every quarter second.
    net: wifi::State,
    net_at: Instant,
    /// The network the network sheet is about.
    net_sheet: String,
    bt: crate::bt::Bt,
    /// The Bluetooth thread's state, copied with the Wi-Fi's.
    bt_st: crate::bt::State,
    /// The device the device sheet is about.
    bt_mac: String,
    /// The headphones sound goes to, if any.
    sound_to: Option<String>,
    touch: touch::Touch,
    /// Software updates.
    updater: crate::update::Updater,
    /// Box art downloads.
    covers: covers::Covers,
    clips: clips::Clips,
    /// When the last update check started, and the build already announced.
    update_checked: Option<Instant>,
    update_told: u32,
    /// Since when ora has been on a network with an address: going online sets the clock,
    /// and checks for updates a little later.
    online_since: Option<Instant>,
    /// When the hardware clock's offset was last saved.
    offset_saved: Instant,
    /// When memory and CPU use were last written to the log.
    stats_at: Instant,
    /// Where the emulators are.
    emu: Emu,
    audio: Option<sdl2::AudioSubsystem>,
    /// The buttons held, for the running game.
    pub pad: crate::retro::Pad,
}

/// Where ora finds libretro cores and the BIOS files they need.
pub struct Emu {
    /// The folder of cores (`<name>_libretro.so`, or `.dll` on Windows).
    pub cores: Option<PathBuf>,
    /// One core for every game, to try a core by hand.
    pub force: Option<PathBuf>,
    pub system: PathBuf,
}

pub const HINT_H: f32 = 64.0;
pub const EDGE: f32 = 96.0;
pub const LR: &str = "LR";

impl App {
    pub fn new(
        g: Gfx,
        a: Assets,
        mut m: Model,
        emu: Emu,
        audio: Option<sdl2::AudioSubsystem>,
        conf: Conf,
    ) -> App {
        let now = Instant::now();
        let settings = SettingsState::new(&m, &conf);
        m.set_region(settings.choice(Id::ConsoleNames));
        m.sort = match conf.get("sort") {
            Some("year") => Sort::Year,
            Some("played") => Sort::Played,
            _ => Sort::Title,
        };
        m.fav_only = conf.flag("favorites_only", false);
        platform::set_time_zone(settings.time_zone());
        platform::set_brightness(settings.level(Id::Brightness));
        crate::power::set_performance(settings.choice(Id::Performance));
        crate::power::set_fan(settings.choice(Id::Fan));
        let wifi = Wifi::start(settings.wifi_on());
        let bt = crate::bt::Bt::start(settings.bt_on());
        let first = m
            .recent
            .first()
            .map_or(DEFAULT_BACKDROP, |&g| m.games[g].art);
        let mut app = App {
            g,
            t: Text::new(),
            a,
            home: HomeState::new(),
            lib: LibState::new(),
            detail: DetailState::new(),
            settings,
            play: PlayState::new(play::screen_mode(conf.get("screen_mode"))),
            files: files::FilesState::new(),
            usb: crate::usb::Usb::start(),
            m,
            saver: false,
            screen: Screen::Home,
            quit: false,
            restart: false,
            now,
            started: now,
            vis_home: Fade::new(0.0, 180.0, 120.0),
            vis_lib: Fade::new(0.0, 180.0, 120.0),
            vis_detail: Fade::new(0.0, 180.0, 120.0),
            vis_settings: Fade::new(0.0, 180.0, 120.0),
            vis_play: Fade::new(0.0, 180.0, 120.0),
            vis_files: Fade::new(0.0, 180.0, 120.0),
            vis_status: Fade::new(0.0, 180.0, 120.0),
            bd_cur: None,
            bd_prev: None,
            bd_want: Some(first),
            bd_mix: Fade::new(1.0, 180.0, 180.0),
            moved_at: now,
            repeating: false,
            ring: RectSpring::new(SNAP),
            ring_target: None,
            ring_snap: true,
            bump_x: Spring::px(0.0, BOUNCE),
            bump_y: Spring::px(0.0, BOUNCE),
            lifts: Lifts::default(),
            ov: None,
            ov_open: false,
            ov_vis: Fade::new(0.0, 180.0, 120.0),
            splash: None,
            sleeping: false,
            sleep_fade: Fade::new(0.0, 300.0, 120.0),
            suspended: false,
            last_input: now,
            dimmed: false,
            hud: None,
            hud_fade: Fade::new(0.0, 120.0, 180.0),
            battery_sim: None,
            battery_asked: false,
            scan: None,
            hint_k: 1.0,
            toast: None,
            toast_prev: None,
            toast_fade: Fade::new(0.0, 150.0, 180.0),
            clock: platform::clock(conf.flag("clock_24h", false)),
            battery: platform::battery(),
            last_poll: now,
            conf,
            conf_dirty: None,
            net: wifi.state(),
            wifi,
            net_at: now,
            net_sheet: String::new(),
            bt_st: bt.state(),
            bt,
            bt_mac: String::new(),
            sound_to: None,
            touch: Default::default(),
            updater: crate::update::Updater::new(),
            covers: covers::Covers::new(),
            clips: clips::Clips::new(),
            update_checked: None,
            update_told: 0,
            online_since: None,
            offset_saved: now,
            stats_at: now,
            emu,
            audio,
            pad: Default::default(),
        };
        if let Some(cc) = settings::country(app.settings.time_zone()) {
            app.wifi.send(crate::wifi::Cmd::Country(cc.to_string()));
        }
        app.saver = app.settings.reduce_transparency();
        app.home_enter(true);
        app.splash_start();
        app
    }

    /// True once the boot splash has handed over to Home.
    pub fn ready(&self) -> bool {
        self.splash.is_none()
    }

    /// Seconds since ora started, for spinners.
    fn secs(&self) -> f32 {
        (self.now - self.started).as_secs_f32()
    }

    /// Something visible moved: restart the 150 ms rest timer.
    fn moved(&mut self) {
        self.moved_at = self.now;
    }

    fn rested(&self) -> bool {
        !self.repeating && self.now - self.moved_at >= Duration::from_millis(150)
    }

    /// A press past the edge: everything focused nudges that way and springs back.
    fn bump(&mut self, b: Button) {
        let v = 420.0;
        match b {
            Button::Left => self.bump_x.kick(-v),
            Button::Right => self.bump_x.kick(v),
            Button::Up => self.bump_y.kick(-v),
            Button::Down => self.bump_y.kick(v),
            _ => {}
        }
    }

    pub fn toast(&mut self, s: &str) {
        // A new toast replaces the old one with a short cross-fade; they never stack.
        if self.toast.is_some() && self.toast_fade.v > 0.0 {
            self.toast_prev = self.toast.as_ref().map(|t| t.0.clone());
            self.toast_fade = Fade::new(0.0, 120.0, 180.0);
        }
        self.toast = Some((s.to_string(), self.now));
        self.toast_fade.set(true);
    }

    fn go(&mut self, s: Screen) {
        if self.screen == Screen::Files && !matches!(s, Screen::Files | Screen::Detail) {
            self.screen = s;
            self.files_left();
        }
        self.screen = s;
        self.vis_files.set(s == Screen::Files);
        self.vis_home.set(s == Screen::Home);
        self.vis_lib.set(s == Screen::Library);
        self.vis_detail.set(s == Screen::Detail);
        self.vis_settings.set(s == Screen::Settings);
        self.vis_play.set(matches!(s, Screen::Game | Screen::Quick));
        if self.splash.is_none() {
            self.vis_status.set(s != Screen::Game);
        }
        self.ring_snap = true;
    }

    pub fn press(&mut self, p: Press) {
        self.last_input = self.now;
        // Buttons do nothing during the splash and are not queued.
        if self.splash.is_some() {
            return;
        }
        if self.sleeping {
            if !p.repeat {
                self.wake();
            }
            return;
        }
        // A dimmed screen: the first press only brightens it.
        if self.dimmed {
            self.undim();
            return;
        }
        match p.b {
            Button::VolumeUp | Button::VolumeDown => {
                let dir: i32 = if p.b == Button::VolumeUp { 5 } else { -5 };
                let v = (self.settings.level(Id::Volume) as i32 + dir).clamp(0, 100) as u8;
                self.settings.set_level(Id::Volume, v);
                self.conf_dirty = Some(self.now);
                self.hud_show(Icon::Volume, v);
                return;
            }
            Button::Power => {
                if !p.repeat {
                    self.sleep();
                }
                return;
            }
            Button::PowerHold => {
                if !matches!(self.ov, Some(overlay::Overlay::Keys(_))) || !self.ov_open {
                    if self.screen == Screen::Game && self.play.can_menu(self.now) {
                        self.quick_open();
                    }
                    self.power_sheet();
                }
                return;
            }
            _ => {}
        }
        if self.ov_open {
            self.overlay_press(p);
            return;
        }
        if p.b == Button::Home {
            if !p.repeat {
                self.home_button();
            }
            return;
        }
        match self.screen {
            Screen::Home => self.home_press(p),
            Screen::Library => self.lib_press(p),
            Screen::Detail => self.detail_press(p),
            Screen::Settings => self.settings_press(p),
            Screen::Game => self.game_press(p),
            Screen::Quick => self.quick_press(p),
            Screen::Files => self.files_press(p),
        }
    }

    /// Home: the quick menu in a game, back to the game from its menu, else Home.
    fn home_button(&mut self) {
        if self.play.running() {
            match self.screen {
                Screen::Game => {
                    // Home is ignored while loading and for 250 ms after.
                    if self.play.can_menu(self.now) {
                        self.quick_open();
                    }
                }
                _ => self.quick_close(),
            }
            return;
        }
        if self.screen != Screen::Home {
            self.go(Screen::Home);
            self.home_enter(false);
        }
    }

    /// Debug keys: F3 reduce transparency, F4 a 5% battery.
    pub fn debug(&mut self, key: &str) {
        match key {
            "F3" => self.toggle_saver(),
            "F4" => {
                self.battery_sim = Some(if self.battery_sim.is_some() { 72 } else { 5 });
                self.battery_asked = false;
            }
            _ => {}
        }
    }

    fn battery_level(&self) -> u8 {
        self.battery_sim.unwrap_or(self.battery.level)
    }

    /// A button or stick is held: that counts as use, for dimming and sleeping.
    pub fn activity(&mut self) {
        self.last_input = self.now;
        if self.dimmed {
            self.undim();
        }
    }

    /// How hard the game wants the motors to run, while it is on screen and vibration is on.
    pub fn rumble(&self) -> [u16; 2] {
        if self.screen == Screen::Game && !self.ov_open && self.settings.vibration() {
            crate::retro::rumble()
        } else {
            [0; 2]
        }
    }

    /// The left stick and dead zone settings, for the input.
    pub fn stick_settings(&self) -> (bool, f32) {
        (self.settings.stick_nav(), self.settings.dead_zone())
    }

    /// The screen at the Brightness setting.
    fn brightness_apply(&mut self) {
        if !self.sleeping && !self.dimmed {
            platform::set_brightness(self.settings.level(Id::Brightness));
        }
    }

    fn undim(&mut self) {
        self.dimmed = false;
        self.brightness_apply();
    }

    fn hud_show(&mut self, i: Icon, v: u8) {
        self.hud = Some((i, v, self.now));
        self.hud_fade.set(true);
    }

    /// Writes the settings and the library's favorites and play time now.
    fn save_now(&mut self) {
        self.settings.to_conf(&mut self.conf);
        self.conf.save();
        self.conf_dirty = None;
    }

    /// Turn off (or restart): the game's progress and the settings are written first.
    fn shut_down(&mut self, restart: bool) {
        self.play_stop();
        self.save_now();
        self.m.save_data();
        self.restart = restart;
        self.quit = true;
    }

    /// Dimming after a while without input, and sleeping after longer. A game being played
    /// never sleeps by itself.
    fn idle_check(&mut self) {
        if self.sleeping || self.splash.is_some() {
            return;
        }
        let idle = self.now - self.last_input;
        if let Some(d) = self.settings.dim_after() {
            if idle >= d && !self.dimmed {
                self.dimmed = true;
                let low = self.settings.level(Id::Brightness).min(10);
                platform::set_brightness(low);
            }
        }
        if let Some(d) = self.settings.sleep_after() {
            let typing = self.ov_open && matches!(self.ov, Some(overlay::Overlay::Keys(_)));
            if idle >= d && self.screen != Screen::Game && !typing {
                self.sleep();
            }
        }
    }

    /// Advances animations by `dt` seconds. Returns true while anything is still moving.
    pub fn update(&mut self, dt: f32, repeating: bool) -> bool {
        self.now = Instant::now();
        self.repeating = repeating;
        let mut busy = self.a.poll(&self.g);
        if self.now - self.last_poll > Duration::from_secs(5) {
            self.last_poll = self.now;
            self.clock = self.clock_text();
            self.battery = platform::battery();
        }
        if self.now - self.stats_at > Duration::from_secs(600) {
            self.stats_at = self.now;
            platform::log_stats("running");
        }
        if self.now - self.offset_saved > Duration::from_secs(60) {
            self.offset_saved = self.now;
            platform::save_clock_offset();
        }
        if self.now - self.net_at > Duration::from_millis(250) {
            self.net_at = self.now;
            self.net = self.wifi.state();
            self.online_check();
            self.covers_update();
            self.clips_update();
            self.bt_update();
            self.files_poll();
        }
        if self.conf_dirty.is_some_and(|t| self.now - t > Duration::from_secs(1)) {
            self.save_now();
        }
        self.idle_check();
        // Asleep: once the screen has faded to black, the machine suspends until the power
        // key. Where it can't, the screen just stays off until any button.
        if self.sleeping && !self.suspended && self.sleep_fade.v >= 1.0 {
            self.suspended = true;
            platform::screen_off();
            platform::suspend();
        }
        // At 5% the dialog asks once per discharge, unless charging.
        let level = self.battery_level();
        if level > 5 || (self.battery.charging && self.battery_sim.is_none()) {
            self.battery_asked = false;
        } else if !self.battery_asked && self.ov.is_none() && self.splash.is_none() {
            self.battery_asked = true;
            self.alert_open();
        }

        match self.screen {
            Screen::Home => self.home_update(),
            Screen::Library => self.lib_update(),
            Screen::Detail => self.detail_update(),
            Screen::Settings => self.settings_update(),
            Screen::Game | Screen::Quick => self.play_update(),
            Screen::Files => self.files_update(),
        }
        if self.ov_open {
            self.overlay_update();
        }

        // Backdrop cross-fade.
        if let Some(want) = self.bd_want {
            let ready = self.a.want_backdrop(want);
            if self.bd_cur != Some(want) && self.rested() && ready && self.bd_mix.done() {
                self.bd_prev = self.bd_cur;
                self.bd_cur = Some(want);
                self.bd_mix = Fade::new(0.0, 180.0, 180.0);
                self.bd_mix.set(true);
            }
        }
        for s in [self.bd_cur, self.bd_prev].into_iter().flatten() {
            self.a.want_backdrop(s);
        }
        busy |= self.bd_mix.step(dt);
        if self.bd_mix.done() && self.bd_prev.is_some() && self.bd_mix.v >= 1.0 {
            self.bd_prev = None;
        }

        // Focus ring.
        if let Some(t) = self.ring_target {
            if self.ring_snap {
                self.ring.jump(t);
                self.ring_snap = false;
            } else {
                self.ring.set(t);
            }
        }
        busy |= self.ring.step(dt);
        busy |= self.bump_x.step(dt);
        busy |= self.bump_y.step(dt);
        busy |= self.lifts.step(dt);
        for f in [
            &mut self.vis_home,
            &mut self.vis_lib,
            &mut self.vis_detail,
            &mut self.vis_settings,
            &mut self.vis_play,
            &mut self.vis_files,
            &mut self.vis_status,
            &mut self.ov_vis,
            &mut self.sleep_fade,
        ] {
            busy |= f.step(dt);
        }
        if !self.ov_open && self.ov_vis.v == 0.0 {
            self.ov = None;
        }
        busy |= self.home_step(dt);
        busy |= self.home_clip(dt);
        busy |= self.lib_step(dt);
        busy |= self.detail_step(dt);
        busy |= self.settings_step(dt);
        busy |= self.play_step(dt);
        busy |= self.files_step(dt);
        busy |= self.overlay_step(dt);
        busy |= self.splash_step(dt);

        if let Some((_, at)) = &self.toast {
            if self.now - *at > Duration::from_millis(2650) {
                self.toast_fade.set(false);
            }
            busy = true;
        }
        if let Some((_, _, at)) = self.hud {
            if self.now - at > Duration::from_millis(1500) {
                self.hud_fade.set(false);
            }
            busy = true;
        }
        busy |= self.hud_fade.step(dt);
        if self.hud_fade.v == 0.0 && self.hud_fade.target == 0.0 {
            self.hud = None;
        }
        busy |= self.toast_fade.step(dt);
        if self.toast_fade.v >= 1.0 {
            self.toast_prev = None;
        }
        if self.toast_fade.v == 0.0 && self.toast_fade.target == 0.0 {
            self.toast = None;
            self.toast_prev = None;
        }
        // Wait for art still decoding, and while the backdrop waits on the rest timer.
        busy || self.a.busy()
            || self.a.fading(self.now)
            || (self.bd_want != self.bd_cur && self.bd_want.is_some())
    }

    pub fn draw(&mut self, present: bool) {
        self.g.begin();
        self.g
            .canvas
            .set_draw_color(sdl2::pixels::Color::RGB(0, 0, 0));
        self.g.canvas.clear();
        self.g.alpha = 1.0;
        self.draw_backdrop();

        let ov = self.ov_vis.eased();
        let under = 1.0 - 0.6 * ov;
        self.hint_k = 1.0 - ov;
        let screens: [(f32, fn(&mut App)); 6] = [
            (self.vis_home.eased(), App::home_draw),
            (self.vis_lib.eased(), App::lib_draw),
            (self.vis_detail.eased(), App::detail_draw),
            (self.vis_play.eased(), App::play_draw),
            (self.vis_settings.eased(), App::settings_draw),
            (self.vis_files.eased(), App::files_draw),
        ];
        for (v, f) in screens {
            if v > 0.0 {
                self.g.alpha = v * under;
                f(self);
            }
        }
        self.hint_k = 1.0;
        self.g.alpha = 1.0;
        self.play_draw_fly();
        if ov > 0.0 {
            self.g.alpha = ov;
            self.overlay_draw();
            self.g.alpha = 1.0;
        }
        let sv = self.vis_status.eased();
        if sv > 0.0 {
            self.g.alpha = sv;
            self.status();
            self.g.alpha = 1.0;
        }
        self.draw_toast();
        self.draw_hud();
        self.splash_draw();
        let s = self.sleep_fade.eased();
        if s > 0.0 {
            self.g.alpha = 1.0;
            self.g
                .fill_rr(RR::new(-10.0, -10.0, W + 20.0, H + 20.0, 0.0), black(s));
        }
        self.t.end_frame();
        self.a.end_frame();
        self.g.finish(present);
    }

    /// How much of the backdrop shows: the splash blooms it, and a game hides it.
    fn backdrop_k(&self) -> f32 {
        let mut k = self.splash_bloom();
        if self.play.game.is_some() {
            k *= self.play.blur.eased();
        }
        k
    }

    fn draw_backdrop(&mut self) {
        if self.saver {
            return;
        }
        let k = self.backdrop_k();
        if k <= 0.0 {
            return;
        }
        let mix = self.bd_mix.eased();
        if let Some(p) = self.bd_prev {
            if let Some(t) = self.a.backdrop_tex(p) {
                self.g.tex_quad(t, 0.0, 0.0, W, H, white(k));
            }
        }
        if let Some(c) = self.bd_cur {
            if let Some(t) = self.a.backdrop_tex(c) {
                let a = if self.bd_prev.is_some() { mix } else { 1.0 };
                self.g.tex_quad(t, 0.0, 0.0, W, H, white(a * k));
            }
        }
    }

    /// The blurred backdrop, clipped to `s`: what glass shows through.
    fn frost(&mut self, s: RR) {
        let uv = [s.x / W, s.y / H, (s.x + s.w) / W, (s.y + s.h) / H];
        let uv = [
            uv[0].clamp(0.0, 1.0),
            uv[1].clamp(0.0, 1.0),
            uv[2].clamp(0.0, 1.0),
            uv[3].clamp(0.0, 1.0),
        ];
        let mix = self.bd_mix.eased();
        let k = self.backdrop_k();
        let mut drew = false;
        if let Some(p) = self.bd_prev {
            if let Some(t) = self.a.backdrop_tex(p) {
                self.g.tex_rr(t, s, uv, white(k));
                drew = true;
            }
        }
        if let Some(c) = self.bd_cur {
            if let Some(t) = self.a.backdrop_tex(c) {
                let a = if self.bd_prev.is_some() { mix } else { 1.0 };
                self.g.tex_rr(t, s, uv, white(a * k));
                drew = true;
            }
        }
        if !drew || k < 1.0 {
            self.g.fill_rr(s, black(if drew { 1.0 - k } else { 1.0 }));
        }
    }

    /// v4 glass. `on` brightens it for the focused thing.
    pub fn glass(&mut self, s: RR, on: bool) {
        if self.saver {
            self.g
                .fill_rr(s, hex(if on { 0x2A2A2F } else { 0x222226 }, 1.0));
            if on {
                self.g.stroke_rr(s, -1.5, 0.0, &|_, _| hex(0x3A3A40, 1.0));
            }
            return;
        }
        let (dy, blur, sa) = if on {
            (24.0, 56.0, 0.36)
        } else {
            (20.0, 48.0, 0.28)
        };
        self.g.shadow(s, dy, blur, sa);
        self.frost(s);
        self.g.fill_rr(s, white(if on { 0.18 } else { 0.08 }));
        self.glass_edge(
            s,
            if on { 0.38 } else { 0.22 },
            if on { 0.18 } else { 0.10 },
        );
    }

    /// Glass in a row without focus: no edges, no shadow, white 5%.
    pub fn glass_quiet(&mut self, s: RR) {
        if self.saver {
            self.g.fill_rr(s, hex(0x17171A, 1.0));
            return;
        }
        self.frost(s);
        self.g.fill_rr(s, white(0.05));
    }

    /// The dark glass of sheets and dialogs (Quick menu, low battery).
    pub fn sheet(&mut self, s: RR) {
        if self.saver {
            self.g.fill_rr(s, hex(0x17171A, 1.0));
            self.g.stroke_rr(s, -1.5, 0.0, &|_, _| hex(0x2A2A2F, 1.0));
            return;
        }
        self.g.shadow(s, 32.0, 80.0, 0.4);
        self.frost(s);
        self.g
            .fill_rr(s, [20.0 / 255.0, 20.0 / 255.0, 24.0 / 255.0, 0.5]);
        self.glass_edge(s, 0.2, 0.08);
    }

    /// A 1.5 px inner hairline, brighter along the top.
    fn glass_edge(&mut self, s: RR, top: f32, side: f32) {
        let reach = s.r.clamp(8.0, 24.0);
        let y0 = s.y;
        let both = 1.0 - (1.0 - top) * (1.0 - side);
        self.g.stroke_rr(s, -1.5, 0.0, &|_, y| {
            let t = ((y - y0) / reach).clamp(0.0, 1.0);
            white(both + (side - both) * t)
        });
    }

    pub fn icon(&mut self, i: Icon, x: f32, y: f32, size: f32, c: Col) {
        let px = (size * self.g.scale).round().max(4.0) as u32;
        let tex = self.a.icon(&self.g, i, px);
        self.g.tex_quad(tex, x, y, size, size, c);
    }

    fn glyph_w(&mut self, label: &str) -> f32 {
        if label == LR {
            64.0
        } else if label.chars().count() > 1 {
            (self.t.measure(label, text::GLYPH) + 24.0).max(40.0)
        } else {
            40.0
        }
    }

    /// A white button glyph: a 40 circle, a pill for longer names, or ◀▶ for Left and Right.
    fn glyph(&mut self, x: f32, cy: f32, label: &str) -> f32 {
        let w = self.glyph_w(label);
        self.g
            .fill_rr(RR::new(x, cy - 20.0, w, 40.0, 20.0), white(0.88));
        if label == LR {
            self.icon(
                Icon::LeftRight,
                x + w / 2.0 - 20.0,
                cy - 20.0,
                40.0,
                black(1.0),
            );
        } else {
            self.t.draw_center(
                &mut self.g,
                label,
                text::GLYPH,
                x + w / 2.0,
                cy - 14.0,
                black(1.0),
            );
        }
        w
    }

    /// The hint bar, bottom right: glyph and label per hint, in order.
    pub fn hints(&mut self, items: &[(&str, &str)]) {
        if items.is_empty() || self.hint_k <= 0.0 {
            return;
        }
        let base = self.g.alpha;
        self.g.alpha = base * self.hint_k;
        let mut widths = Vec::new();
        let mut total = 12.0 + 28.0;
        for (i, (g, l)) in items.iter().enumerate() {
            let gw = self.glyph_w(g);
            let lw = self.t.measure(l, text::CAPTION);
            widths.push(gw + 12.0 + lw);
            total += gw + 12.0 + lw + if i > 0 { 32.0 } else { 0.0 };
        }
        let x0 = W - EDGE - total;
        let y = H - 28.0 - HINT_H;
        self.glass(RR::new(x0, y, total, HINT_H, 32.0), false);
        let mut x = x0 + 12.0;
        for (i, (g, l)) in items.iter().enumerate() {
            let gw = self.glyph(x, y + 32.0, g);
            self.t.draw(
                &mut self.g,
                l,
                text::CAPTION,
                x + gw + 12.0,
                y + 14.0,
                white(1.0),
            );
            x += widths[i] + 32.0;
        }
        self.g.alpha = base;
    }

    fn wifi_on(&self) -> bool {
        self.settings.wifi_on() && self.net.connected.is_some()
    }

    /// Wi-Fi, battery and clock in a glass pill at the top right. The percentage shows
    /// at 20% and below, or always with Battery percentage on.
    fn status(&mut self) {
        let clock = self.clock.clone();
        let level = self.battery_level();
        let pct = (level <= 20 || self.settings.battery_pct()).then(|| format!("{}%", level));
        let tw = self.t.measure(&clock, text::CLOCK);
        let pw = pct
            .as_ref()
            .map_or(0.0, |p| self.t.measure(p, text::CLOCK) + 12.0);
        let w = 28.0 + 32.0 + 20.0 + pw + 44.0 + 20.0 + tw + 28.0;
        let (x, y) = (W - EDGE - w, 40.0);
        self.glass(RR::new(x, y, w, 64.0, 32.0), false);
        let wifi = if self.wifi_on() {
            Icon::Wifi
        } else {
            Icon::WifiOff
        };
        self.icon(wifi, x + 28.0, y + 16.0, 32.0, white(1.0));
        let low = level <= 10;
        let c = if low { hex(0xFF6A5C, 1.0) } else { white(1.0) };
        let mut bx = x + 80.0;
        if let Some(p) = &pct {
            self.t.draw(&mut self.g, p, text::CLOCK, bx, y + 12.0, c);
            bx += pw;
        }
        let by = y + 20.0;
        self.battery_icon(bx, by, 1.0, level, c);
        self.t.draw(
            &mut self.g,
            &clock,
            text::CLOCK,
            bx + 64.0,
            y + 12.0,
            white(1.0),
        );
    }

    /// The battery glyph, 44×24 at scale 1, filled to `level`.
    fn battery_icon(&mut self, bx: f32, by: f32, k: f32, level: u8, c: Col) {
        let s = |v: f32| v * k;
        self.g.stroke_rr(
            RR::new(bx + s(1.25), by + s(1.25), s(37.5), s(21.5), s(6.5)),
            -s(1.25),
            s(1.25),
            &|_, _| c,
        );
        self.g.fill_rr(
            RR::new(bx + s(40.5), by + s(8.0), s(2.5), s(8.0), s(1.25)),
            c,
        );
        let fill = (level as f32 * 0.305).max(3.0);
        self.g.fill_rr(
            RR::new(
                bx + s(5.0),
                by + s(5.0),
                s(fill),
                s(14.0),
                s(3.5).min(s(fill) / 2.0),
            ),
            c,
        );
    }

    /// The volume level, top center like a toast: the icon and a bar.
    fn draw_hud(&mut self) {
        let Some((icon, v, _)) = self.hud else {
            return;
        };
        let e = self.hud_fade.eased();
        if e <= 0.0 {
            return;
        }
        self.g.alpha = e;
        let w = 440.0;
        let y = 40.0 - 12.0 * (1.0 - e);
        let r = RR::new((W - w) / 2.0, y, w, 64.0, 32.0);
        if self.screen == Screen::Game {
            self.g.fill_rr(r, black(0.55));
        } else {
            self.glass(r, false);
        }
        self.icon(icon, r.x + 28.0, r.cy() - 16.0, 32.0, white(1.0));
        let track = RR::new(r.x + 84.0, r.cy() - 6.0, w - 84.0 - 32.0, 12.0, 6.0);
        self.g.fill_rr(track, white(0.18));
        self.g.bar_fill(track, v as f32 / 100.0, white(1.0));
        self.g.alpha = 1.0;
    }

    /// Toasts: glass, top center, in with a 12 px drop. Over a game the pill skips the blur.
    fn draw_toast(&mut self) {
        let Some((msg, _)) = self.toast.clone() else {
            return;
        };
        let e = self.toast_fade.eased();
        if let Some(prev) = self.toast_prev.clone() {
            self.toast_pill(&prev, 1.0 - e, 0.0);
        }
        if e > 0.0 {
            let drop = if self.toast_prev.is_some() {
                0.0
            } else {
                12.0 * (1.0 - e)
            };
            self.toast_pill(&msg, e, drop);
        }
    }

    fn toast_pill(&mut self, msg: &str, a: f32, drop: f32) {
        if a <= 0.0 {
            return;
        }
        let tw = self.t.measure(msg, text::LABEL);
        let w = tw + 64.0;
        let y = 40.0 - drop;
        self.g.alpha = a;
        let r = RR::new((W - w) / 2.0, y, w, 64.0, 32.0);
        if self.screen == Screen::Game {
            self.g.fill_rr(r, black(0.55));
        } else {
            self.glass(r, false);
        }
        self.t.draw(
            &mut self.g,
            msg,
            text::LABEL,
            (W - tw) / 2.0,
            y + 12.0,
            white(1.0),
        );
        self.g.alpha = 1.0;
    }

    /// Draws the ring at its glide position, nudged by any bump. Screens under a sheet
    /// leave it to the sheet, and the splash draws its own.
    fn draw_ring(&mut self) {
        if self.ov_open || self.splash.is_some() {
            return;
        }
        self.draw_ring_now();
    }

    fn draw_ring_now(&mut self) {
        if self.ring_target.is_none() {
            return;
        }
        let r = self.ring.get().moved(self.bump_x.x, self.bump_y.x);
        self.g.ring(r, white(1.0));
    }

    /// F3 on a PC: flips Display & Sound › Reduce transparency.
    pub fn toggle_saver(&mut self) {
        let on = !self.saver;
        self.settings.set_from_sheet(Id::ReduceTransparency, 0, on);
        self.settings_changed(Id::ReduceTransparency);
        self.toast(if on {
            "Reduce transparency on"
        } else {
            "Reduce transparency off"
        });
    }

    /// Sleep: a game pauses in its Quick menu (which writes its battery save), settings are
    /// written, the screen fades to black, then the machine suspends.
    fn sleep(&mut self) {
        if self.sleeping {
            return;
        }
        if self.screen == Screen::Game && self.play.can_menu(self.now) {
            self.quick_open();
        }
        self.save_now();
        self.m.save_data();
        self.sleeping = true;
        self.suspended = false;
        self.sleep_fade.set(true);
    }

    fn wake(&mut self) {
        self.sleeping = false;
        self.dimmed = false;
        self.last_input = self.now;
        self.sleep_fade.set(false);
        self.brightness_apply();
        // The clock and battery moved on while asleep.
        self.clock = self.clock_text();
        self.battery = platform::battery();
    }

    /// The status bar's clock, 24-hour or not as set.
    fn clock_text(&self) -> String {
        platform::clock(self.settings.clock24())
    }

    /// On a network, with an address.
    fn online(&self) -> bool {
        self.settings.wifi_on() && self.net.connected.is_some() && self.net.ip.is_some()
    }

    /// Going online sets the clock from the internet and checks for an update (and again
    /// every 6 hours online); a new build is announced once.
    fn online_check(&mut self) {
        let online = self.online();
        if !online {
            self.online_since = None;
        } else if self.online_since.is_none() {
            self.online_since = Some(self.now);
            platform::sync_time();
        }
        let due = self
            .update_checked
            .is_none_or(|t| self.now - t > Duration::from_secs(6 * 3600));
        // A little after joining, once the clock is set (the download needs it for TLS).
        let settled = self
            .online_since
            .is_some_and(|t| self.now - t > Duration::from_secs(10));
        if due && settled && self.splash.is_none() {
            self.update_checked = Some(self.now);
            self.updater.check();
        }
        if let crate::update::Phase::Available(b) = self.updater.phase() {
            if b != self.update_told && self.screen != Screen::Game {
                self.update_told = b;
                self.toast("Software update available");
            }
        }
    }
}

/// Moves a scroll offset so the item after the focused one stays whole, and the one before.
pub fn row_scroll(cur: f32, f: usize, n: usize, w: f32, gap: f32) -> f32 {
    if n == 0 {
        return 0.0;
    }
    let left = |i: usize| EDGE + i as f32 * (w + gap);
    span_scroll(cur, left(f.saturating_sub(1)), left((f + 1).min(n - 1)) + w)
}

/// Moves a scroll offset as little as it can so `lo..hi` (unscrolled) is on screen.
pub fn span_scroll(cur: f32, lo: f32, hi: f32) -> f32 {
    let mut s = cur;
    if hi - s > W - EDGE {
        s = hi - (W - EDGE);
    }
    if lo - s < EDGE {
        s = lo - EDGE;
    }
    s.max(0.0)
}
