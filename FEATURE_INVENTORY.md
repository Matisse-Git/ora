# Feature inventory

The contract for the refactor: every line here must still work afterwards. Written from the
code at `e7573eb`. IDs are stable; `UI_AUDIT.md` and `UI_PROPOSAL.md` refer to them.
"HW" = built but, per README "Not yet", never confirmed on the RP5.

Every menu row and setting is listed in full, with its file and line, in `UI_AUDIT.md`
(U-ids). This file covers features; §9 lists the settings as the persisted contract.

## 1. System and boot

| ID | Feature | Implemented in |
|---|---|---|
| F-01 | Boots from microSD via OpenABL BLS entries, no boot menu (`timeout 0`) | `os/board/rp5/boot/loader/*`, `post-image.sh` |
| F-02 | Two panel variants (RP5, RP5 Visionox), picked by devicetree in OpenABL | `os/board/rp5/dts/qcom/*`, `post-image.sh` |
| F-03 | Quiet boot: no console, no cursor, no getty, no login | `1-ora.conf`, `post-build.sh` (removes S50getty), `inittab` |
| F-04 | "Boot log on screen" entry (`ora.debug`, 5 s hold) | `2-boot-log.conf`, `ora-session` |
| F-05 | Read-only squashfs root, A/B system partitions | `genimage.cfg`, `ora_rp5_defconfig` |
| F-06 | First boot makes and formats the exFAT `ORA` partition to fill the card; never reformats | `S20storage` |
| F-07 | Folder tree on ORA (`games/<7 consoles>`, `saves`, `bios`, `system`, `logs`) | `S20storage` |
| F-08 | Logs readable on a PC: `ora.txt`, `dmesg.txt`, `input.txt`, `sound.txt`, `wifi.txt`, `first-boot.txt` | `ora-session`, `S20storage`, `S40sound`, `S41wifi` |
| F-09 | Periodic `sync` so logs survive a hard power-off | `ora-session` |
| F-10 | ora restarted if it crashes or exits | `inittab` (`respawn`), `ora-session` loop |
| F-11 | Screen rotation from the panel shape; `ora.rotate=` / `ORA_ROTATE` override | `main.rs` `rotation` |
| F-12 | Touch rotation override `ora.touch_rotate=` / `ORA_TOUCH_ROTATE` | `main.rs` `touch_rotation` |
| F-13 | GPU firmware built into the kernel; DSP firmware started after rootfs | `os/external.mk`, `ora.fragment`, `S30dsp`, `post-build.sh` |
| F-14 | Mesa shader cache persisted on ORA | `ora-session` (`XDG_CACHE_HOME`) |
| F-15 | Clock kept across reboots without network (saved time + RTC offset) | `S21clock`, `platform.rs` `save_clock_offset` |
| F-16 | Version info: build number + commit in `/etc/ora-release` | `post-build.sh`, `patch-image.sh`, `update.rs` `current` |

## 2. Build and release (developer-facing, still features)

| ID | Feature | Implemented in |
|---|---|---|
| F-20 | Full Buildroot image in CI with cached output and incremental clean | `image.yml`, `br-clean-changed.sh`, `br-trim-for-cache.sh` |
| F-21 | Quick image: rebuild only ora and patch it into the last image | `ora.yml`, `patch-image.sh` |
| F-22 | Core symbol check fails the build on an unopenable core | `check-cores.sh` |
| F-23 | Manual core `dlopen` check on Arm | `check-cores.yml`, `.github/tools/dltest.c` |
| F-24 | Publish `build-<n>` releases with manifest, keep newest five | `publish-update.sh` |
| F-25 | Windows development build with fake library, fake Wi-Fi/BT/USB, F3/F4/F11 debug keys | `main.rs`, `model.rs` `fake`, `wifi.rs`, `bt.rs`, `usb.rs` (`ORA_USB`) |
| F-26 | Scripted screenshots: `--press`, `--shot`, `--at`, `Tap:x:y`, `W`, `ORA_ONLINE` | `main.rs` |
| F-27 | `ORA_FPS=1` frame timing | `main.rs` |
| F-28 | `tools/testcore` libretro test core | `tools/testcore/` |
| F-29 | CLI paths: `--games --saves --cores --core --bios --data --empty --1x --fullscreen --device` | `main.rs` |

## 3. Home and library

| ID | Feature | Implemented in |
|---|---|---|
| F-30 | Boot splash that hands its ring to Home's focus | `ui/splash.rs` |
| F-31 | Home: hero art of the focused game over its blurred backdrop, cross-fade after 150 ms rest | `ui/home.rs`, `ui/mod.rs` `draw_backdrop` |
| F-32 | Continue row: up to 12 games, most recent first (played, then filled); box art in a card shaped to the cover; the focused card crossfades to its newest save screenshot after resting 1 s (U5) | `model.rs` `scan`, `ui/home.rs` `home_shot_step` |
| F-33 | Console row: Favorites, All games, each console with games | `model.rs` `shelves`, `ui/home.rs` |
| F-34 | Top bar: Settings and Power buttons | `ui/home.rs` `home_press` |
| F-35 | Gameplay clip plays in the hero after 0.7 s (silent, looping) | `ui/home.rs`, `video.rs` |
| F-36 | Home X on a Continue card opens its detail page | `ui/home.rs:262` |
| F-37 | Empty library: Add games button, Y rescans | `ui/home.rs` `empty_press` |
| F-38 | Library grid per shelf: tall/square/wide shapes, focused name, favorite badges, scrollbar | `ui/library.rs` |
| F-39 | Library L1/R1 change console, L2/R2 jump a letter (with letter flash), Y favorite | `ui/library.rs` `lib_press` |
| F-40 | Library options: Sort by (Title/Year/Most played), Favorites only — persisted | `ui/overlay.rs` `lib_sheet`, `ui/settings.rs` `library_conf` |
| F-41 | Game detail: art, title, meta, blurb; Resume / Start over or Play; Saves (only with saves: the Load slots, A starts the game from that save, U3); Favorite; More | `ui/detail.rs`, `ui/play.rs` `slots_*` |
| F-42 | Detail More: emulator name, Delete game (confirm; .cue tracks/.m3u discs too, saves kept) | `ui/overlay.rs` `game_sheet`, `alert_delete`, `model.rs` `delete_files` |
| F-43 | Console names by region (Americas / Europe / Japan) | `model.rs` `set_region`, Settings › Games |
| F-44 | Library scan: per-console extensions, `.cue`/`.m3u` hide their parts, cleaned titles | `model.rs` `scan`, `listed_files`, `clean_title` |
| F-45 | Favorites and play time persisted (`library.txt`) | `store.rs`, `model.rs` `save_data` |
| F-46 | Rescan games (Settings), automatic rescan after Add games / Files changes | `ui/home.rs` `library_reload`, `ui/addgames.rs`, `ui/files.rs` `files_left` |

## 4. Playing

| ID | Feature | Implemented in |
|---|---|---|
| F-50 | libretro frontend (software-rendered cores; GL refused) | `retro.rs` |
| F-51 | Six cores: FCEUmm, Snes9x, Gambatte, mGBA, Genesis Plus GX, PCSX ReARMed; N64 mapped but no core | `os/package/libretro-*`, `ui/play.rs` `core_name` |
| F-52 | Launch animation from the card/art to the game frame; B cancels while loading | `ui/play.rs` `play_launch`, `game_press` |
| F-53 | Battery saves (`.srm`) loaded and written (on Quick menu, quit, stop) | `retro.rs`, `ui/play.rs` |
| F-54 | Resume point: written on Quit, sleep-to-off, power off; Resume / Start over | `ui/play.rs` `quit_game`, `play_stop` |
| F-55 | Save states: 8 slots with screenshots; overwrite asks for A again | `ui/play.rs` `slots_*`, `model.rs` `read_saves` |
| F-56 | Load: slots + Resume point | `ui/play.rs` `slots_open(true)` |
| F-57 | Screen modes: Pixel perfect, Fit, Fill; sharp-bilinear scaling; the last one chosen is kept for the next game and after a restart (U3) | `ui/play.rs` `MODES`, `core_sharpen` |
| F-58 | Audio paced to the queue (±2% speed nudge) | `ui/play.rs` `core_run` |
| F-59 | Software volume (squared curve) | `ui/play.rs` `core_run` |
| F-60 | Rumble to controller or RP5 haptics, gated by Vibration | `input.rs` `rumble`, `retro.rs` `rumble`, `ui/mod.rs` `rumble` |
| F-61 | Analog sticks to the core (RetroPad analog) | `input.rs` `retro_pad`, `retro.rs` `input_state` |
| F-62 | Quick menu over the paused game: Resume, Save, Load, Volume, Brightness, Screen, Performance (U4), Settings, Quit | `ui/play.rs` `quick_*` |
| F-63 | Quit flies the frame into Home's first Continue card and adds play time | `ui/play.rs` `quit_game` |
| F-64 | Settings reachable from the Quick menu; B returns to it | `ui/settings.rs` `From::Quick` |
| F-65 | Core option override: Game Boy colorization off | `retro.rs` `default_override` |
| F-66 | BIOS folder passed as system dir | `main.rs`, `retro.rs` `Dirs` |
| F-67 | "Stand-in" play of made-up games (dev) | `ui/play.rs` `play_update` |

## 5. Input and global controls

| ID | Feature | Implemented in |
|---|---|---|
| F-70 | RP5 gamepad mapping added at runtime; udev marks it a joystick; `retroid` module loaded | `input.rs` `RP5_MAP`, `99-retroid-pocket.rules`, `S12input` |
| F-71 | Any SDL controller (incl. Bluetooth) navigates | `input.rs` |
| F-72 | Keyboard navigation (dev and USB keyboards) | `input.rs` `key` |
| F-73 | Left stick moves focus (setting) with dead zone (setting) | `input.rs`, Settings › Controls |
| F-74 | D-pad repeat 380/90/60 ms | `input.rs` |
| F-75 | Volume keys anywhere, with HUD | `ui/mod.rs` `press`, `draw_hud` |
| F-76 | Power short = sleep; hold 800 ms = Power sheet (pauses a game first) | `input.rs`, `ui/mod.rs` `press` |
| F-77 | Home = Home screen; in a game opens/closes the Quick menu | `ui/mod.rs` `home_button` |
| F-78 | Touch: tap focuses, tap again activates, drag moves focus, left-edge swipe goes back | `ui/touch.rs`, `main.rs` |
| F-79 | On-screen keyboard: abc/ABC/123/#+=, Shift and caps lock, cursor (L1/R1, tap), B delete, Y show password, Start submits | `ui/keys.rs` |
| F-80 | Edge bump feedback, one gliding focus ring, focus lift | `ui/mod.rs` `bump`, `ring`, `Lifts` |
| F-81 | Hint bar per screen | `ui/mod.rs` `hints` |

## 6. Power, display, thermal

| ID | Feature | Implemented in |
|---|---|---|
| F-90 | Brightness (squared curve, 2% floor) | `platform.rs` `set_brightness` |
| F-91 | Dim after 1/2/5 min/never (also during a game) | `ui/mod.rs` `idle_check` |
| F-92 | Sleep after 2/5/10 min/never (never during a game or typing) | `ui/mod.rs` `idle_check` |
| F-93 | Sleep: pause game into Quick menu, save, fade, backlight off, suspend-to-RAM (HW); wake on any button | `ui/mod.rs` `sleep`, `wake`, `update`; `platform.rs` `suspend` |
| F-94 | Power sheet: Sleep, Restart, Turn off (writes Resume point first) | `ui/overlay.rs` `power_sheet`, `ui/mod.rs` `shut_down` |
| F-95 | Low battery alert at 5%, once per discharge, not while charging | `ui/mod.rs` `update`, `ui/overlay.rs` `alert_*` |
| F-96 | Status pill: Wi-Fi, battery (red ≤10%, % ≤20% or always), clock | `ui/mod.rs` `status` |
| F-97 | Performance profiles: Battery saver / Balanced / Max (CPU + GPU governors, CPU cap) (HW) | `power.rs` `set_performance` |
| F-98 | Fan profiles: Quiet / Auto / Cool by shifting active trip points (HW) | `power.rs` `set_fan`, `ora.fragment` |
| F-99 | Boot fan speed, PWM fan cooling map | patch `9997-set-boot-fanspeed`, `sm8250-pwm-fan-cooling.dtsi` |
| F-100 | Reduce transparency (no blur, solid surfaces): Display & Sound switch, saved; F3 on a PC flips the same switch (U3; was keyboard-only "battery saver") | `ui/mod.rs` `toggle_saver`, `debug` |

## 7. Connectivity and services

| ID | Feature | Implemented in |
|---|---|---|
| F-110 | Wi-Fi on/off (rfkill), honored at boot | `wifi.rs`, `S41wifi` |
| F-111 | Network list (≤12; joined, saved, signal), join open/saved/secured, hidden network by name | `wifi.rs`, `ui/settings.rs` `build_wifi`, `ui/keys.rs` |
| F-112 | Network sheet: IP address, Forget | `ui/overlay.rs` `network_sheet` |
| F-113 | Regulatory country from time zone | `ui/settings.rs` `country`, `wifi.rs` |
| F-114 | DHCP, clock from NTP once online | `S41wifi`, `platform.rs` `sync_time` |
| F-115 | Bluetooth on/off; list (≤12); pair/connect; device sheet Disconnect/Forget (HW) | `bt.rs`, `ui/settings.rs` `build_bt`, `ui/bluetooth.rs` |
| F-116 | Bluetooth pairings persisted across reboots | `bt.rs` `save_pairings`, `S39bluetooth`, `post-build.sh` |
| F-117 | Game sound follows Bluetooth headphones (bluez-alsa) (HW) | `ui/bluetooth.rs` `sound_follow`, `S42bluealsa` |
| F-118 | Software update: auto-check online + every 6 h, toast once, install to the other slot, restart; previous system kept as a boot entry | `update.rs`, `ui/settings.rs` `settings_system`, `ui/mod.rs` `online_check` |
| F-119 | Add games over Wi-Fi: web page + QR, PUT uploads, progress, BIOS target, rescan on close | `share.rs`, `share.html`, `ui/addgames.rs` |
| F-120 | Box art from libretro-thumbnails: automatic once online / after new games, manual from Settings; user PNGs honored; `.missing` | `boxart.rs`, `ui/covers.rs`, `art.rs` |
| F-121 | Gameplay videos from ScreenScraper (dev id + account typed on device or in `screenscraper.txt`) | `clips.rs`, `ui/clips.rs` |
| F-122 | USB drive auto-mount at `/run/usb`, eject | `usb.rs` |
| F-123 | Files: browse card and USB; shortcuts Games/Saves/Box art/Videos/BIOS; preview (art, picture, clip); viewer for pictures (L/R next), video with sound, text | `ui/files.rs`, `files.rs`, `video.rs` |
| F-124 | Files actions: mark (Y), Copy, Move, Paste (Start) / cancel (Select), Rename, New folder, Info, Delete (with saves/art/video of a game), Eject; background copy with progress; replace / keep both; `system` read-only; card folders protected | `ui/files.rs`, `files.rs` |
| F-125 | Time zone (46 cities), 24-hour clock, set date and time by hand | `ui/settings.rs`, `ui/overlay.rs` `clock_sheet`, `platform.rs` |
| F-126 | Speakers and headphone jack routing (both on, fixed levels) (HW) | `S40sound`, `asound.conf` |
| F-127 | Toasts (cross-fade, never stack) | `ui/mod.rs` `toast` |

## 8. Visual system

| ID | Feature | Implemented in |
|---|---|---|
| F-130 | v4 "Glass" surfaces: frost from the backdrop, quiet glass for unfocused rows, sheets | `ui/mod.rs` `glass`, `glass_quiet`, `sheet` |
| F-131 | Code-painted placeholder art, console renders (PNG override in `assets/consoles/`), icons | `art.rs`, `vector.rs`, `assets.rs` |
| F-132 | Async texture painting with 120 ms fade-in | `assets.rs` |
| F-133 | Spring/fade motion spec (snap, glide, bounce) | `anim.rs` |
| F-134 | Idle frame loop sleeps until input | `main.rs`, `input.rs` `next_wake` |

## 9. Persisted settings (`/ora/system/ora.conf`)

Every key must still be read with the same meaning, or migrated, after the refactor.

| Key | Values (default) | Set by | Applied by |
|---|---|---|---|
| `brightness` | 0–100 (60) | Display & Sound › Brightness, Quick › Brightness | `platform::set_brightness` |
| `dim` | 0–3 → 1/2/5 min/never (1) | Power › Dim screen after | `idle_check` |
| `sleep` | 0–3 → 2/5/10 min/never (1) | Power › Sleep after | `idle_check` |
| `battery_percent` | on/off (off) | Display & Sound › Battery percentage | `status` |
| `volume` | 0–100 (60) | Display & Sound › Volume, Quick › Volume, volume keys | `core_run` |
| `wifi` | on/off (on) | Wi-Fi switch | `wifi.rs`, also read by `S41wifi` |
| `bluetooth` | on/off (on) | Bluetooth switch | `bt.rs` |
| `stick_moves_focus` | on/off (on) | Controls | `input.rs` |
| `dead_zone` | 0–100 (30) | Controls | `input.rs` (÷200) |
| `vibration` | on/off (on) | Controls | `App::rumble` |
| `performance` | 0–2 (1) | Power › Performance, Quick › Performance | `power::set_performance` |
| `fan` | 0–2 (1) | Power › Fan | `power::set_fan` |
| `console_names` | 0–2 (0) | Games › Console names | `Model::set_region` |
| `time_zone` | zone name (`Etc/UTC`) | System › Date and time › Time zone | `platform::set_time_zone`, Wi-Fi country |
| `clock_24h` | on/off (off) | System › Date and time › 24-hour clock | clock text |
| `sort` | title/year/played | Library options | `Model::sort` |
| `favorites_only` | on/off (off) | Library options | `Model::fav_only` |
| `screen_mode` | pixel_perfect/fit/fill (fit) | Quick › Screen (U3) | `PlayState::mode` |
| `reduce_transparency` | on/off (off) | Display & Sound › Reduce transparency (U3) | `App::saver` |

Other persisted state: `library.txt`, `screenscraper.txt`, `wpa_supplicant.conf`,
`bluetooth.tar`, `clock`, `clock-offset`, saves, art, videos (see `ARCHITECTURE.md` §4).
