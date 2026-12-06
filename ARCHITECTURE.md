# ora architecture

Phase 0 recon, written from the code at `e7573eb` (branch `refactor/minimal`). Nothing here
is measured on hardware: timings are what the code asks for, not what the RP5 does.
"Unverified" marks a claim that only the handheld can confirm.

## 1. The repository

| Path | Lines | What it is |
|---|---|---|
| `src/*.rs` | 9.2k | ora's backend: rendering, input, libretro, Wi-Fi, Bluetooth, updates, scraping, files |
| `src/ui/*.rs` | 10.2k | every screen, sheet and the navigation model |
| `src/share.html` | 157 | the page served by "Add games over Wi-Fi" |
| `assets/fonts/` | | Figtree (the only runtime asset; everything else is painted in code) |
| `tools/testcore/` | 414 | a tiny libretro core for trying the frontend on Windows |
| `os/` | | the Buildroot external tree: defconfig, kernel config and 61 patches, devicetrees, rootfs overlay, 7 packages |
| `.github/` | | three workflows and five scripts: full image, quick image, core check, publish |

One binary, `ora`, is the whole user-facing system. It is a single SDL2 process with helper
threads; there is no compositor, display server, session manager, D-Bus client or web
runtime. The same source runs on Windows (`cargo run`) against made-up data and fake
Wi-Fi/Bluetooth/USB backends, chosen with `#[cfg(target_os = "linux")]`.

## 2. Build and image assembly

Nothing builds locally for the handheld; GitHub Actions does it all.

**Full image** — `.github/workflows/image.yml`, on pushes to `main` that touch `os/**`:

1. Buildroot 2026.11 with `os/configs/ora_rp5_defconfig` and `BR2_EXTERNAL=os`.
2. Bootlin aarch64 glibc toolchain; ccache; the whole `output/` is cached and restored.
   `br-clean-changed.sh` dirclean's only the packages whose recipes, patches or devicetrees
   changed since the cached commit; `br-trim-for-cache.sh` strips objects before saving.
3. Kernel: Linux 7.2 + `os/board/rp5/linux/patches/*` (ROCKNIX SM8250 set, refreshed),
   `linux.config` (ROCKNIX's) + `ora.fragment` (no initramfs, GPU firmware built in,
   writable trip points). `os/external.mk` copies the A650 firmware into the kernel tree
   before it builds (`LINUX_PRE_BUILD_HOOKS`).
4. Packages: Mesa (freedreno, GBM, EGL, GLES), SDL2 (KMSDRM, GLES), ALSA utils,
   wpa_supplicant (+cli), iw, wireless-regdb, BlueZ 5 (+client, audio/HID/HoG plugins),
   bluez-alsa, ffmpeg (+swscale), libcurl/curl + OpenSSL + CA certs, tzdata, exfatprogs,
   sgdisk, util-linux (+partx), host Rust, `ora`, and six libretro cores
   (`os/package/libretro-*`: fceumm, gambatte, genesis-plus-gx, mgba, pcsx-rearmed, snes9x).
5. `post-build.sh` copies the needed firmware out of linux-firmware (A650, ADSP, CDSP, SLPI,
   VPU, ath11k QCA6390, QCA BT), writes `/etc/ora-release` (build = commit count),
   creates `/boot` and `/ora` mount points, points `/var/lib/bluetooth` at `/tmp/bluetooth`,
   and deletes `S50getty`.
6. `post-image.sh` builds the 256 MB FAT boot partition (kernel, both RP5 dtbs,
   `loader/` entries with the root PARTUUID substituted, a README), `dtbs.tar` for updates,
   then `genimage` with `genimage.cfg`, then `xz` → `ora-rp5.img.xz`.
7. `check-cores.sh` fails the build if any core has an undefined symbol nothing in the
   image defines.
8. On `main`, `publish-update.sh` makes release `build-<n>` with `system.squashfs`, `Image`,
   `dtbs.tar`, `update.txt` (sizes + SHA-256) and the card image; keeps the newest five.

**Quick image** — `.github/workflows/ora.yml`, on pushes that touch only `src/`, `assets/`
or Cargo files: builds `ora` natively on an Arm runner, downloads the last full image,
swaps `/usr/lib/ora` inside its squashfs (`patch-image.sh`), re-packs and publishes with the
previous release's kernel and dtbs. It skips itself when the push also touched `os/`.

**Core check** — `.github/workflows/check-cores.yml`, manual: `dlopen`s every core inside
the newest release's root (chroot on an Arm runner) with `.github/tools/dltest.c`.

### The card

| # | Name | Type | Size | Holds |
|---|---|---|---|---|
| 1 | `ORA-BOOT` | FAT32, ESP type | 256 MB | `loader/`, `Image`, `Image-b`, `dtbs/qcom/*.dtb`, `README.txt`, `logs/` (bind-mounted to ORA) |
| 2 | `ora-system` | squashfs zstd, read-only | 768 MB | system A (fixed PARTUUID `…0002`) |
| 3 | `ora-system-b` | squashfs | 768 MB | system B, zeroed until the first update (`…0003`) |
| 4 | `ORA` | exFAT | rest | made on first boot: `games/<console>/`, `saves/`, `bios/`, `system/`, `logs/`, later `art/`, `videos/` |

## 3. Boot chain

| Step | Who | What | File |
|---|---|---|---|
| 1 | OpenABL (user-flashed `abl`) | reads BLS entries from the card's FAT partition; `timeout 0`, default `1-ora.conf`; dtb from its *Device model* menu | `os/board/rp5/boot/loader/*` |
| 2 | Kernel (EFI stub) | `root=PARTUUID=… rootfstype=squashfs ro quiet loglevel=3 console=tty3 vt.global_cursor_default=0 video=efifb:off`; no initramfs; GPU firmware built in | `loader/entries/1-ora.conf`, `linux/ora.fragment` |
| 3 | BusyBox init | mounts proc, `mount -a`, hostname, runs `/etc/init.d/rcS` | `rootfs-overlay/etc/inittab` |
| 4 | `rcS` (Buildroot) | runs every `S??*` in order, sequentially | Buildroot skeleton |
| 5 | `tty1::respawn` | `/usr/bin/ora-session` → `ora --device`, restarted 1 s after it exits | `rootfs-overlay/usr/bin/ora-session` |

The boot log entry `2-boot-log.conf` is the same with `console=tty0 loglevel=7 ora.debug`
(ora-session then waits 5 s so the messages stay readable). After an update a third entry,
`3-ora-previous.conf`, boots the previous system.

### Init scripts, in run order

Buildroot's own scripts are marked (BR); the rest are in `os/board/rp5/rootfs-overlay/etc/init.d/`.

| Script | Blocks boot? | What it does |
|---|---|---|
| `S01seedrng` (BR) | briefly | seeds the kernel's random pool from the last boot |
| `S02sysctl` (BR, BusyBox) | briefly | applies `/etc/sysctl.conf` if present (none is shipped) |
| `S11modules` (BR) | briefly | loads anything listed in `/etc/modules` |
| `S10udev` (BR, eudev) | yes | starts udevd, triggers and settles |
| `S12input` | no | `modprobe retroid` (a pad that appears later is picked up by ora) |
| `S20storage` | yes (first boot: seconds) | mounts `ORA-BOOT` at `/boot`; first boot makes partition 4 with `sgdisk`/`partx` and formats exFAT; mounts `/ora`; makes the folder tree; bind-mounts `/ora/logs` over `/boot/logs` |
| `S21clock` | no | restores the clock from `/ora/system/clock` if the RTC is behind it; saves it on stop |
| `S30dsp` | no | writes `start` to every offline remoteproc (ADSP/CDSP/SLPI firmware is only on the rootfs) |
| `S39bluetooth` | no | untars `/ora/system/bluetooth.tar` into `/tmp/bluetooth`, `modprobe hidp`; tars it back on stop |
| `S30dbus-daemon` (BR) | briefly | the system bus BlueZ and bluealsa use |
| `S40bluetoothd` (BR, BlueZ) | no | starts `bluetoothd` |
| `S40sound` | no (backgrounded) | waits up to 20 s for card 0, sets ~40 `amixer` controls (speakers + headphones), dumps everything to `logs/sound.txt` |
| `S41wifi` | no (backgrounded) | brings up `lo`; `modprobe ath11k_pci`, waits up to 30 s for a wireless interface, `iw reg reload`, rfkill if Wi-Fi is off in `ora.conf`, starts `wpa_supplicant -B`, `udhcpc -b`, then 25 s of diagnostics into `logs/wifi.txt` |
| `S42bluealsa` | no | `bluealsa -p a2dp-source` |
| `S50getty` | — | deleted in `post-build.sh` |

Not installed since Batch 6: BusyBox `syslogd`/`klogd`/`crond` (`busybox.fragment`) and
ifupdown's `S40network` (`ora_rp5_defconfig`). Before, they were in the image (Batch 0's file
list) with nothing reading syslog, no crontab, and only `lo` to bring up.

Also from the overlay: `etc/asound.conf` (default PCM = `plug` → `hw:0,0`),
`etc/bluetooth/main.conf` (name "ora", Just Works pairing, auto-reconnect), three udev rules
(two mask interface renaming, one marks the RP5 gamepad as a joystick, mode 0666).

### ora-session

Exports `SDL_VIDEODRIVER=kmsdrm`, `SDL_AUDIODRIVER=alsa`, `XDG_CACHE_HOME=/ora/system/cache`
(Mesa's shader cache survives reboots), truncates `logs/ora.txt`, and starts two background
loops: one that dumps `dmesg`, `/proc/bus/input/devices`, `lsmod` and udev properties 20 s
after boot, and one that runs `sync` every 15 s forever. Then it loops `ora --device`.

## 4. ora at runtime

### Process and threads

`main.rs` builds SDL (video, game controller, audio), the `Gfx` canvas (vsync, 1920×1080
logical, rotated 270° on the portrait panel unless `ora.rotate=` says otherwise), `Assets`,
the `Model`, and `ui::App`, then runs one loop:

```
wait for an event (or poll while anything animates) → Input::event → presses
→ App::press for each → App::update(dt) → App::draw → present (vsync)
```

When nothing moves, the loop blocks in `SDL_WaitEventTimeout` (up to 1 s, or the next D-pad
repeat), so idle Home costs no frames. `ORA_FPS=1` prints frame times.

| Thread | Started by | Lives | Does |
|---|---|---|---|
| main | — | always | input, UI, libretro core (the core runs on the UI thread) |
| asset painters | `assets.rs` | per job | paint art, blur backdrops, decode PNGs |
| Wi-Fi | `wifi.rs` `Wifi::start` | always | wpa_supplicant control socket, scans, joins, DHCP restarts |
| Bluetooth | `bt.rs` `Bt::start` | always | polls `bluetoothctl` (every few s; every 2 s with the tab open) |
| USB | `usb.rs` `Usb::start` | always | watches for a USB disk, mounts it at `/run/usb` |
| updater | `update.rs` | per check/install | `curl` manifest, writes the other system partition |
| box art | `boxart.rs` | per run | GitHub API + raw downloads via `curl` |
| clips | `clips.rs` | per run | ScreenScraper API via `curl` |
| file ops | `files.rs` `Worker` | per copy/move | copy/move with progress |
| share server | `share.rs` | while Add games is open | HTTP on port 80 (8080 fallback) |
| ffmpeg readers | `video.rs` | per clip | read raw RGBA from an `ffmpeg` child process |

### Rendering

Everything is SDL_Renderer on the GLES2 backend over KMS/DRM. `gfx.rs` turns rounded rects,
rings, shadows, arcs and gradients into triangles for `SDL_RenderGeometry` with a feathered
edge instead of MSAA. `text.rs` rasterises each Figtree string once per style
(`ab_glyph`) into a cached texture. `vector.rs` + `art.rs` paint icons, placeholder box art,
console renders and the blurred backdrop on the CPU. The whole UI is designed at 1920×1080
and rotated in `Gfx::finish` for the 1080×1920 panel. Games are drawn as a texture (raw, or a
"sharp bilinear" integer-upscaled copy) inside the same frame. There is no kernel or
bootloader splash of ora's own; the first ora frame is the in-app splash. Whether the
kernel's built-in Tux logo (`CONFIG_LOGO=y`) flashes before it is unverified.

### Persistent state (all on `ORA`)

| File | Written by | Holds |
|---|---|---|
| `system/ora.conf` | `store.rs` `Conf::save`, 1 s after a change, and on sleep/shutdown | every setting (§6) plus library sort and favorites-only |
| `system/library.txt` | `Model::save_data` | favorite flag and minutes played per game |
| `system/screenscraper.txt` | `clips.rs` `Account::save` | ScreenScraper user/password, developer id/password |
| `system/wpa_supplicant.conf` | wpa_supplicant (`update_config=1`) | saved networks |
| `system/bluetooth.tar` | `bt.rs` after each change, `S39bluetooth` on stop | BlueZ pairings |
| `system/clock`, `system/clock-offset` | `S21clock`, `platform::save_clock_offset` | last known time; RTC-to-real-time offset |
| `system/cache/` | Mesa | shader cache |
| `saves/<console>/<game>.srm/.state1-8/.resume` (+ `.png`) | the core, `play.rs` | battery saves, slots, Resume point, screenshots |
| `art/<console>/*.png`, `videos/<console>/*.mp4` | `boxart.rs`, `clips.rs` (or the user) | box art, gameplay clips; `.missing` lists misses |
| `logs/*.txt` | ora-session, init scripts | `ora`, `dmesg`, `input`, `sound`, `wifi`, `first-boot` |

## 5. Subsystems

### Display and GPU
Freedreno/Mesa GLES via SDL KMSDRM. The panel is portrait (two panel variants, picked by
dtb in OpenABL). Brightness: `platform::set_brightness` writes the first
`/sys/class/backlight/*` on a squared curve (2% floor); `screen_off` writes 0. The kernel
patches add a DPU inline rotator and QSEED scaler work, but ora currently rotates in its own
renderer (`gfx.rs`). **USB-C DisplayPort:** the kernel has `CONFIG_DRM_MSM_DP=y` and DP-audio
patches, but ora has no code for a second connector, hot-plug, or switching output; SDL
picks display 0. External display support is therefore kernel-only today.

### Input and hotkeys
`input.rs` maps keyboard keys and SDL game controllers to ora's `Button`s. The RP5 pad
(`retroid` driver, `3-sm8250-0008-retroid-gamepad.patch`) gets an SDL mapping string at
runtime (`RP5_MAP`). The left stick moves focus (setting), triggers become L2/R2 past 50%,
D-pad repeat is 380 ms then 90 ms then 60 ms. Volume keys and the power key arrive as
keyboard keycodes; the power key becomes `Power` (short) or `PowerHold` (800 ms).
Games see port 0 only, as a RetroPad with analog sticks (`Input::retro_pad`); Home is never
passed to the game. Rumble goes to the controller or the RP5's `spmi_haptics` through SDL
haptic. Global buttons, handled before any screen (`ui/mod.rs` `App::press`):

| Button | Anywhere | In a game |
|---|---|---|
| Volume ± | volume ±5, HUD | same |
| Power (short) | sleep | opens Quick menu, then sleeps |
| Power (hold) | Power sheet | opens Quick menu and the Power sheet |
| Home | back to Home | opens / closes the Quick menu (ignored while loading and 250 ms after) |

There are no in-game hotkey combos (e.g. Select+Start) and no remapping.

### Audio
ALSA only, no PulseAudio/PipeWire. `S40sound` routes MultiMedia1 to both the WSA881x
speaker amps and the WCD938x headphone codec at fixed levels, so speakers and the jack
play at once (switching is in README's "Not yet"). `asound.conf` makes `default` a `plug` on
`hw:0,0`. Game audio is an SDL `AudioQueue` (512-sample buffers, the core's rate), with
the core's speed nudged ±2% to keep ~3 frames queued (`play.rs` `core_run`). **Volume is
software only:** samples are scaled by `volume²` in ora; the hardware mixer is never
touched and UI sounds don't exist. Bluetooth audio: when `bt.rs` sees connected
headphones it sets `AUDIODEV=bluealsa:DEV=<mac>,PROFILE=a2dp` and reopens the game's queue
(`ui/bluetooth.rs` `sound_follow`).

### Power, sleep, thermal, fan
- **Idle:** after the *Dim screen* time the backlight drops to ≤10%; after the *Sleep* time
  ora sleeps, except while a game is on screen or the keyboard is open (`App::idle_check`).
- **Sleep** (`App::sleep` → `App::update`): a running game is paused into its Quick menu
  (which writes its battery save), settings and library are written, the screen fades to
  black over 300 ms, then `platform::screen_off()` and `platform::suspend()` write
  `mem` to `/sys/power/state` on the UI thread. The write returns on wake; the next press
  calls `App::wake`. Where suspend fails the screen stays off until a button (unverified
  which happens on the RP5). No Wi-Fi/BT/ffmpeg quiesce happens before suspend.
- **Low battery:** a dialog once per discharge at 5%, offering Sleep / Save & Sleep.
- **Off / restart:** `App::shut_down` writes the Resume point and settings, the main loop
  exits, `platform::power_off` runs `/sbin/poweroff` or `/sbin/reboot`; init runs `rcK`
  (clock and Bluetooth pairings saved) and unmounts.
- **Performance profiles** (`power.rs`): Battery saver (schedutil, CPU top speed capped at 70%),
  Balanced (schedutil, full speed), Max (`performance` CPU and GPU governors). GPU uses
  `simple_ondemand` except on Max.
- **Fan profiles** (`power.rs`): the fan stays under kernel thermal control (pwm-fan bound
  to trip points in `sm8250-pwm-fan-cooling.dtsi`); Quiet / Auto / Cool shift every active
  trip point +10 °C / 0 / −10 °C (`CONFIG_THERMAL_WRITABLE_TRIPS`). Boot fan speed comes
  from patch `9997-set-boot-fanspeed`.
- Battery and charging are read from `/sys/class/power_supply` every 5 s.

### Network
`wifi.rs` talks to `wpa_supplicant` over its control socket (no `wpa_cli` at runtime),
switches the radio with rfkill, sets the regulatory country from the time zone, and
restarts `udhcpc` after joins. "Online" = joined with an address; going online runs
`ntpd -n -q` once and, 10 s later, an update check (repeated every 6 h).

### Bluetooth
BlueZ driven by spawning `bluetoothctl` with a deadline per call (`bt.rs`); a scan child
runs while the Bluetooth tab is open. Pairing uses Just Works. Controllers become SDL
game controllers through `hidp`/`uhid`; ora uses whichever pad sends events, but games
only ever see one merged port 0.

### Storage and USB
`S20storage` owns the card; `usb.rs` mounts the first partition of a USB-bus disk at
`/run/usb` and unmounts on eject or removal. `files.rs` + `ui/files.rs` are a full file
manager (copy, move, rename, new folder, delete, info, eject, viewer for pictures, video,
text).

### Updates (OTA)
`update.rs`: `curl` reads `update.txt` from the latest GitHub release; Install streams
`system.squashfs` straight onto the partition that isn't running, the kernel to
`Image`/`Image-b`, unpacks `dtbs.tar` over `/boot/dtbs`, checks SHA-256 as it goes, then
atomically rewrites the BLS entries (new system first, old as "ora (before the update)").
Restart finishes it. There is no automatic fallback if the new system fails to boot: the
user has to pick the previous entry in OpenABL's menu.

### Scraping and media
Box art: libretro-thumbnails on GitHub, no account, fuzzy name matching (`boxart.rs`).
Gameplay clips: ScreenScraper, needs a developer id (typed on the handheld or in
`screenscraper.txt`), looked up by name/size/CRC (`clips.rs`). Both start on their own once
online and after new games arrive, and from Settings › Games. Home plays the focused
game's clip through an `ffmpeg` child process after 700 ms (`video.rs`, `ui/home.rs`).

### Adding games over Wi-Fi
`share.rs` serves `share.html` on port 80 while the Add games sheet is open; files arrive by
HTTP PUT as `.part` and are renamed when whole; the sheet shows a QR code (`qrcodegen`).
There is no authentication: anyone on the same network can upload while the sheet is open.

## 6. The emulator launch pipeline

1. **Scan** (`model.rs` `Model::scan`): each `games/<console>/` folder; extensions per console
   (`model::extensions`); `.cue`/`.m3u` hide the files they list; titles cleaned from file
   names; `library.txt` merged; `recent` = played games by last-save time, filled to 12.
2. **Pick**: Home's Continue card (A), Library tile → Detail → Resume / Start over / Play.
3. **`play_launch`** (`ui/play.rs`): the art grows from the card to the game rect; `Screen::Game`.
4. **250 ms later, `core_start`**: `core_name(console)` →
   `/usr/lib/libretro/<core>_libretro.so` (fixed one core per console, no choice);
   `Core::load` (`retro.rs`) `dlopen`s it, sets the system dir (`/ora/bios`) and save dir
   (`/ora/saves/<console>`), loads the `.srm`, the game, and with Resume the `.resume`
   state. Cores asking for OpenGL are refused, so N64 has no core.
5. **`core_run`** every frame: runs as many `retro_run`s as wall time asks for, feeds the
   sound queue, uploads the frame; `core_sharpen` makes the sharp-bilinear copy.
6. **Home** → Quick menu (`quick_open`: pauses audio, writes the battery save). Its grid:
   Resume, Save (8 slots), Load (slots + Resume), Volume, Brightness, Screen (Pixel perfect /
   Fit / Fill), Settings, Quit.
7. **Quit** (`quit_game`): writes `.resume`, adds play time, moves the game to the front of
   Continue, frees the core (writing `.srm`), and flies the frame into Home's first card.

Core options: only one override exists (`gambatte_gb_colorization=disabled`,
`retro.rs` `default_override`); no per-game or per-core settings are stored.

## 7. The UI stack

### Layers, drawn back to front each frame (`App::draw`)

1. Black clear, then the blurred backdrop of the focused game (cross-faded; hidden in a game).
2. Screens, each with its own fade: Home, Library, Detail, Play (game + Quick menu),
   Settings, Files. Several can be partly visible during a cross-fade.
3. The flying frame after Quit.
4. One overlay (`ui/overlay.rs` `Overlay`): a sheet, the keyboard, an alert, or Add games.
   The screen behind drops to 40%.
5. The status pill (Wi-Fi, battery, clock), hidden in a game.
6. Toast, then the volume HUD.
7. The splash (ring draws, wordmark, bloom; 1.4–4 s; input ignored).
8. The sleep fade to black.

### Screens and overlays

| Thing | Kind | File | Opened from | B goes to |
|---|---|---|---|---|
| Splash | layer | `ui/splash.rs` | start, Restart on Windows | — |
| Home | screen | `ui/home.rs` | start, Home button, B from most screens | — |
| Library | screen | `ui/library.rs` | Home console row | Home (focus on that console) |
| Detail | screen | `ui/detail.rs` | Home X on a Continue card, Library A, Files A on a game | where it came from |
| Game | screen | `ui/play.rs` | Continue A, Detail Resume/Play/Start over | B cancels while loading only |
| Quick menu | screen | `ui/play.rs` | Home in a game, Power in a game | the game |
| Save / Load slots | sub-view | `ui/play.rs` | Quick menu | Quick menu |
| Settings | screen, 7 tabs | `ui/settings.rs` | Home top bar, Quick menu › Settings | Home, or the Quick menu |
| Files | screen | `ui/files.rs` | Settings › Games › Files | up a folder, then Settings (rescans if games moved) |
| Sheets | overlay | `ui/overlay.rs` | Library X, Detail More, Power, network, device, Date and time, Videos, About | close |
| Keyboard | overlay | `ui/keys.rs` | Wi-Fi password/hidden name, ScreenScraper fields, Files rename/new folder | close |
| Alerts | overlay | `ui/overlay.rs` | low battery, delete game | close |
| Add games | overlay | `ui/addgames.rs` | Settings › Games, empty Home | close (rescans) |
| Touch | input | `ui/touch.rs` | taps focus/activate; drag moves focus; edge swipe = back | — |

There is no first-boot setup flow, no separate power menu screen (it's a sheet), and no
in-game overlay drawn over a running game other than toasts and the HUD.

### Navigation, back and focus model

- One `App` owns all state; `App::go(screen)` switches screens and fades them.
  `From` (`ui/mod.rs`) records where Settings and Detail were opened from, so B returns
  there. Everything else hard-codes its parent.
- **Home** always returns to Home (out of a game it opens the Quick menu instead).
- **Focus:** one white ring (`App::ring`, a spring) moves to `ring_target`, which each
  screen's `*_update` sets. Pressing past an edge "bumps". Overlays take the ring.
- **Focus memory:** Home keeps an index per band (top bar, Continue, consoles) and lands on
  the nearest item the first time a band is entered; Settings keeps a focus per tab but
  **resets it to 0 on every tab switch** (`settings_press` L1/R1); Library resets to the first
  game when switching consoles; Detail always starts on its first button; Files keeps focus
  per folder level; the Quick menu always opens on Resume.
- **Library:** L1/R1 switch console, L2/R2 jump a letter, Y favorite, X options.
- **Settings:** L1/R1 switch tabs, Up/Down rows, Left/Right adjust, A activates.
- No keyboard is needed except to type a Wi-Fi password, a hidden network, ScreenScraper
  credentials or a file name, all through the on-screen keyboard.

### Settings, as shipped (`SettingsState::new`, `ui/settings.rs:184`)

| Tab | Rows |
|---|---|
| Display & Sound | Brightness · Volume · Battery percentage |
| Wi-Fi | Wi-Fi switch · networks (≤12) · Join other network |
| Bluetooth | Bluetooth switch · devices (≤12) |
| Power | Performance · Fan · Dim screen after · Sleep after |
| Controls | Vibration · Stick moves focus · Stick dead zone |
| Games | Add games over Wi-Fi · Refresh library · Box art · Videos (sheet: Get videos · ScreenScraper login · ScreenScraper developer key) · Console names · Files (value: microSD free space) |
| System | Software update · Date and time (sheet: Time zone · 24-hour clock · date and time steppers) · About (sheet: Version · Commit · Linux kernel) |

The full menu tree, every sheet and every row with file references goes in `UI_AUDIT.md`
(Phase 1).

## 8. Power button to game

Assumes a card already set up (ORA exists), OpenABL defaulting to the card, and at least one
game played before. Times are from the code; boot-stage times are unmeasured.

| # | Input | What happens | Where |
|---|---|---|---|
| 1 | **Power (hold)** | SoC boots, OpenABL reads `loader.conf` (`timeout 0`), loads `Image` + the dtb chosen in its menu | OpenABL, `boot/loader/` |
| 2 | | Kernel starts quietly on tty3, GPU firmware from the kernel image, mounts the squashfs root by PARTUUID | `1-ora.conf`, `ora.fragment` |
| 3 | | BusyBox init: `mount -a`, then `rcS` runs each `S??` in turn: udev trigger+settle, `S12input` loads the pad driver, `S20storage` mounts `/boot` and `/ora`, `S21clock`, `S30dsp` starts the DSPs, Bluetooth restore + bluetoothd, `S40sound` and `S41wifi` fork into the background, bluealsa | `etc/init.d/` |
| 4 | | init respawns `ora-session` on tty1; it starts the log and `sync` loops, then runs `ora --device` as a child | `usr/bin/ora-session` |
| 5 | | ora: reads `ora.conf`, scans `/ora/games` (whole tree, every boot), applies time zone, brightness, performance, fan; starts Wi-Fi, Bluetooth and USB threads; opens KMS/DRM, GLES, the gamepad | `main.rs`, `App::new` |
| 6 | | Splash: ring, wordmark, bloom; exits no sooner than 1.4 s and as soon as the first backdrop is painted (≤4 s). **Buttons are ignored, not queued** | `ui/splash.rs` |
| 7 | | Home appears with focus on the first Continue card: the most recently played game | `home_enter(true)` |
| 8 | **A** | `play_launch(resume = true)`: art grows; 250 ms later the core loads with the `.srm` and the Resume point | `ui/home.rs:248`, `ui/play.rs:339`, `:449` |
| 9 | | First frame: the game fades in. Playing. | `play_update` |

**Inputs from boot to game: 2** (power, A) when the game is the most recent one; the
splash and every boot stage need nothing. The first boot on a new card adds partition
creation and formatting in `S20storage`. Another game: 2 + its distance in the Continue row,
or via the console row → Library → Detail (≥5 inputs).

What stands between power and Home, by code: `S10udev`'s settle, a full games scan on every
start, and a 1.4 s minimum splash. (Until Batch 6, `S12input` added up to 5 s of a second
`udevadm settle`.)
Everything else is backgrounded.

## 9. Noticed in passing (input to Phase 1, nothing changed)

These are recorded for `UI_AUDIT.md` / `DEAD_CODE.md`; none is acted on here. Fixed later on
`refactor/minimal`: the Quick-menu sliders and tab focus (U1), Load state, the two battery
savers and the screen mode (U3), the `ntpd` daemon and the second settle (Batch 6); see
`REFACTOR_REPORT.md`.

- **Quick menu › Brightness** changes the stored value but never calls `brightness_apply`,
  so the screen doesn't change until the next wake or undim; Quick-menu Volume and
  Brightness also never mark settings dirty, so they are only saved on sleep or shutdown
  (`ui/play.rs` `quick_press`, cf. `ui/settings.rs` `settings_changed`).
- **Detail › More › Load state** only shows a toast ("Start the game, then press Home"): an
  unwired row.
- **Two "Battery saver"s:** Performance › Battery saver (CPU cap) and the visual battery saver
  (no blur, solid surfaces), which is reachable only with a keyboard's F3 (`App::debug`).
  README lists the latter as a feature.
- **Settings tab focus resets to the first row** on every L1/R1, so there's no per-tab memory.
- **Quick menu › Screen** mode (Pixel perfect / Fit / Fill) is per session, never saved.
- Stale comments: `bt.rs` and `S39bluetooth` mention `S40bluetoothd` restoring pairings
  (it's `S39bluetooth`); `S41wifi`'s header says networks live in `/ora/system` but falls
  back to `/tmp`.
- Kernel config carries NFS client and server, Btrfs, ext4, VT/fbcon and the boot logo;
  whether any is needed is for `DEAD_CODE.md` (all "uncertain" until proven).
- Background work that never stops: `ntpd` daemon from `S41wifi` (ora also runs a one-shot
  `ntpd -q`), the 15 s `sync` loop, `S41wifi`'s 25 s diagnostic tail, bluealsa with no
  headphones, the Bluetooth poll every few seconds even with Bluetooth unused.
- No USB-C video-out handling in ora (kernel only), no hotkey combos, no remapping, one
  player only, no core choice or core options, no automatic rollback after a bad update.
