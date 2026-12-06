# ora

A console operating system for the Retroid Pocket 5. The handheld boots straight into ora's
own interface (no Android, no desktop), in the spirit of a console's system software.
"ora" is a working name.

- **Interface:** Rust and SDL2, drawn from the v4 "Glass" design. It runs on Windows for
  development and on the handheld through KMS/DRM.
- **System:** a Buildroot image with Linux 7.2, ROCKNIX's RP5 patches and devicetree, BusyBox
  init, and ora started full screen. GitHub Actions builds it; see [os/README.md](os/README.md)
  for putting it on the handheld.
- **Games:** libretro cores run inside ora (`src/retro.rs`), with save states, battery saves
  and a Resume point per game.

## Run it on Windows

You need Rust (MSVC), CMake and the Visual Studio Build Tools. SDL2 is compiled from source,
so the first build takes a few minutes.

```powershell
cargo run --release
```

The window is 1920×1080 scaled to half size. Pass `--1x` for full size or `--fullscreen` to
fill the screen.

| Handheld | Keyboard |
|---|---|
| D-pad | Arrow keys |
| A / B / X / Y | Z / X / A / S |
| L1 / R1 | Q / W |
| L2 / R2 | 1 / 2 |
| Start / Select | Enter / Right Shift |
| Home | Esc |

Any game controller works too, and the left stick acts as the D-pad.

These keys are for development only:

| Key | Action |
|---|---|
| F3 | Battery saver: solid surfaces on black, no blur |
| F4 | A 5% battery, which brings up the low battery alert; again to charge |
| F11 | Fullscreen |
| - / = | Volume down / up, as the handheld's volume keys |
| P | The power key: press to sleep, hold for the Power menu |

Pass `--empty` to start with no games, to see the empty library.

### Real games

Without flags ora shows a made-up library. To run real games:

```powershell
cargo build --release --workspace
cargo run --release -- --games D:\games --core target\release\testcore.dll
```

- `--games <dir>` scans `<dir>\<console>\`, with the folders `nes`, `snes`, `gb`, `gba`,
  `genesis`, `ps1` and `n64`.
- `--saves <dir>` holds battery saves, save states and their screenshots. It defaults to a
  `saves` folder beside the games folder.
- `--cores <dir>` holds libretro cores named as on the handheld (`snes9x_libretro.dll` and so
  on), and `--core <file>` runs every game in one core.
- `--bios <dir>` holds BIOS files.
- `--data <dir>` holds what ora remembers: `ora.conf` (settings) and `library.txt`
  (favorites and play time). It defaults to a `system` folder beside the games folder.

`tools/testcore` is a tiny libretro core for trying all this without an emulator: any file
works as its game. The d-pad moves a square, each button lights a bar, A plays a tone, Start
counts up in battery save RAM, and save states keep it all.

`ORA_FPS=1` prints frame times each second.
`ORA_ROTATE=270` draws the picture turned, the way the handheld's sideways panel gets it.
On the handheld, `ora --device` runs full screen on KMS/DRM.

### Screenshots without touching the keys

```powershell
cargo run --release -- --1x --press Down,Right,A --shot out/library.png
```

This waits for the boot splash, presses each button 300 ms apart, waits for every animation to
settle, saves the frame and quits.

- `W` in the list waits one step, and `F3` / `F4` press those debug keys.
- `Tap:x:y` in the list taps there, in the 1920×1080 frame. A mouse click is a tap too.
- `ORA_ONLINE=1` starts the made-up Wi-Fi joined, for what needs the internet (box art,
  updates).
- `--at 900` saves the frame 900 ms after the last press instead of waiting for things to
  settle. Without `--press`, it counts from start, which is how to catch the splash midway.

## What works

[FEATURE_INVENTORY.md](FEATURE_INVENTORY.md) lists every feature with the files that implement
it; [ARCHITECTURE.md](ARCHITECTURE.md) explains how the system and the interface fit together,
and [UI_PROPOSAL.md](UI_PROPOSAL.md) where each screen and setting lives. In short:

- **Home, Library and game pages** in the v4 "Glass" design: the focused game's art over its
  blurred backdrop, a Continue row, a console row, grids per console, favorites and sorting.
- **Playing:** software-rendered libretro cores (NES, SNES, Game Boy, GBA, Genesis,
  PlayStation) with battery saves, eight save slots, a Resume point, screen modes and rumble.
  Home opens the Quick menu.
- **Settings:** display, sound, Wi-Fi, Bluetooth, controls, performance and fan profiles,
  storage, the clock and software updates.
- **Getting games on:** a PC, the Add games page over Wi-Fi, or Files with a USB drive; box
  art from libretro's thumbnails and gameplay videos from ScreenScraper.
- **Power:** sleep, dimming, the low battery alert, and turning off or restarting.
- **Touch:** a tap focuses, a tap on what has the focus does what A does, a drag moves the
  focus, a swipe in from the left goes back.

Everything moves on the v4 springs: snap (k 700, c 41), glide (k 600, c 49) and bounce
(k 900, c 30). Held D-pad repeats after 380 ms, then every 90 ms, then every 60 ms after a
second. When nothing moves, ora sleeps until the next input.

## Not yet

- **Interface:** the light theme and button maps.
- **Games:** core options, multi-disc switching, OpenGL cores (so N64), and switching
  between the speakers and the headphone jack.
- What has and hasn't been tried on the RP5 is tracked in
  [HARDWARE_TEST_CHECKLIST.md](HARDWARE_TEST_CHECKLIST.md).

## Art

- **Game art:** box art (see above), or else painted in `src/art.rs`.
- **Console renders:** drawn stand-ins. A transparent PNG at `assets/consoles/<id>.png`
  replaces one. The ids are `nes`, `genesis`, `gb`, `snes`, `ps1`, `n64` and `gba`.
- **Font:** Figtree, under the SIL Open Font License (`assets/fonts/OFL.txt`).

## Layout

| Path | What it holds |
|---|---|
| `src/gfx.rs` | Shapes as anti-aliased triangles through `SDL_RenderGeometry` |
| `src/text.rs` | Figtree text, rasterized once per string and cached |
| `src/vector.rs` | A tiny CPU rasterizer for icons and art |
| `src/art.rs` | Placeholder art, the backdrop blur, console stand-ins and icons |
| `src/assets.rs` | Textures painted on worker threads that fade in when ready |
| `src/anim.rs` | Springs and fades |
| `src/input.rs` | Buttons from a keyboard or controller, and D-pad repeat |
| `src/model.rs` | The library: scanned from a folder, or made up |
| `src/platform.rs` | The machine: battery, brightness, suspend, power, storage, the clock |
| `src/wifi.rs` | Wi-Fi through wpa_supplicant's control socket, on its own thread |
| `src/bt.rs` | Bluetooth through `bluetoothctl`, on its own thread |
| `src/power.rs` | Performance and fan profiles through sysfs |
| `src/usb.rs`, `src/files.rs` | USB drives, and listing, copying and moving files |
| `src/boxart.rs`, `src/clips.rs` | Box art from libretro's thumbnails, videos from ScreenScraper |
| `src/video.rs` | Clips and pictures decoded by ffmpeg |
| `src/store.rs` | `ora.conf` and `library.txt` |
| `src/share.rs`, `share.html` | The page that adds games over Wi-Fi |
| `src/update.rs` | Software updates from GitHub releases, into the other system partition |
| `src/retro.rs` | The libretro frontend: loads a core and runs it a frame at a time |
| `tools/testcore/` | A tiny libretro core for trying the frontend |
| `os/` | The Buildroot tree for the RP5 image ([os/README.md](os/README.md)) |
| `src/ui/` | The screens: `splash`, `home`, `library`, `detail`, `settings`, `files`, `keys` (the on-screen keyboard), `play` (the game and Quick menu), `overlay` (sheets and dialogs), `addgames`, `bluetooth`, `covers`, `clips`, `touch`, and `cards` (the settings cards they share) |
