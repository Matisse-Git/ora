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

- **Home**
  - The focused game's art, sharp and masked, over its own blurred backdrop.
  - The Continue row, the console row, and the Settings and Power buttons.
  - Focus memory per row, edge bumps, and rows that glide.
  - The hero and backdrop swap once focus rests for 150 ms.
- **Library**
  - Grids for tall, square and wide box art, with the focused name and favorite badges.
  - The fade into the backdrop and the scrollbar.
  - L1 / R1 to change console, L2 / R2 to jump a letter, Y to favorite.
- **Game detail**
  - Art on the right and a glass panel.
  - Resume, Start over or Play, then Favorite and More.
- **Boot splash**
  - The ring draws itself, the wordmark rises, the backdrop blooms, and the ring becomes
    Home's focus ring.
- **Settings**
  - Display, Sound, Wi-Fi, Bluetooth, Controls, Performance, Storage and System on L1 / R1,
    with a sliding tab pill.
  - Display: brightness, dim screen, sleep, battery percentage. Sound: volume. Controls:
    whether the stick moves focus, its dead zone, and vibration. Performance: Battery saver,
    Balanced or Max (CPU governor and top speed, GPU governor), and the fan Quiet, Auto or
    Cool (moves the thermal trip points the kernel runs the fan by). Storage: the card's free
    space, adding games over Wi-Fi, box art, rescan. System: console names by region, time zone, 24-hour clock, the
    date and time by hand, software update, versions.
  - Add games over Wi-Fi: a sheet with a QR code and address; the page it serves sends files
    into the right console's folder, with progress on both ends.
  - Software update: checks GitHub's releases once online, downloads into the other system
    partition, then asks for a restart. On Windows the check is real and the install acted out.
  - Wi-Fi: networks in range (strongest first, saved ones joined without a password), the
    password keyboard (A types at the cursor, L1 / R1 move it, B deletes before it, X cycles
    abc, ABC, 123 and #+= (every symbol), Shift twice locks capitals, Y shows the password,
    Start joins; tapping the field puts the cursor there),
    hidden networks by name, and Forget. On Windows the networks are made up: eight characters
    or more join.
  - Bluetooth: paired, connected and nearby devices; A pairs and connects, and a connected
    one opens Disconnect and Forget. Game sound moves to headphones while they're connected
    (bluez-alsa), and back. On Windows the devices are made up.
  - Every setting is saved and comes back at the next start.
- **Playing**
  - The art grows into the game's frame while the core starts, then the game fades in.
  - Software-rendered libretro cores, with sound paced to the audio queue and the volume
    setting applied, and rumble through the controller and the RP5's vibration motor.
  - Screen modes: Pixel perfect (whole-number scale), Fit and Fill, the last two scaled
    sharp-bilinear.
  - Home opens the Quick menu: Resume, Save, Load, Volume, Brightness, Screen, Settings, Quit.
  - Save and Load show eight slots with real screenshots; a used slot asks for A again.
  - Quit writes a Resume point and flies the frame back into Home's first Continue card.
  - The made-up library's games play as a stand-in picture.
- **Sheets**
  - Library X: sort, favorites only.
  - Detail More: load state, the emulator, and delete (asks first; a .cue's tracks and an
    .m3u's discs go too, saves stay).
  - Power: sleep, restart, turn off. On the handheld these suspend, reboot and power off,
    after writing the game's Resume point.
- **Small states**
  - Low battery alert at 5% (not while charging), the empty library with Add games (Y
    rescans), loading,
    sleep, the volume bar and toasts.
- **Power and idle**
  - The power key sleeps, held it opens Power. The screen dims and then sleeps after the
    times in Settings; a game being played only dims.
- **Everywhere**
  - The status pill (with the battery percentage when low or turned on), hint bar and toasts.
  - One focus ring that glides between items on the v4 springs.
  - Battery saver.
  - Touch: a tap focuses, a tap on what has the focus does what A does, a drag moves the
    focus like the D-pad, and a swipe in from the left edge goes back. `ora.touch_rotate=`
    on the kernel command line turns touches if the panel's touch layer is mounted turned.
- **Box art**
  - From libretro's thumbnails (no account), matched loosely by name: once online, after
    games arrive, and from Settings › Storage. Saved to `art/<console>/` beside the games
    folder (`/ora/art` on the handheld), where your own PNGs also work. Continue cards show
    the newest save's screenshot, or else the box art; they and library tiles take that
    picture's own shape (library tiles stand on their cell's bottom edge);
    art far outside that sits whole over a blurred fill of itself.
- **Gameplay videos**
  - Home plays the focused game's clip, silent and looping, where its art was, fading in
    after 0.7 s. ffmpeg decodes it (no ffmpeg: the art stays).
  - Clips come from ScreenScraper, after box art and from Settings › Storage › Videos, saved
    to `videos/<console>/<game>.mp4` beside the games folder. Your own MP4s also work.
  - ScreenScraper needs a developer id and password, and (for a bigger daily quota) your
    member login. Type them in Settings › Storage › Developer id and ScreenScraper account;
    they are kept in `system/screenscraper.txt`, which can also be edited by hand.
- **Files** (Settings › Storage › Files)
  - The card and a USB drive in the USB-C port (mounted at `/run/usb` while plugged in;
    only disks on the USB bus), then shortcuts to Games, Saves, Box art, Videos and BIOS.
    Folders first, then by name; games show their titles, console folders their names.
  - The preview shows box art, a picture, or a clip (silent, after 0.7 s). A opens: a game's
    page, pictures full screen (Left and Right for the next), videos with sound, text files
    read-only.
  - Y marks rows; X has Copy, Move, Rename, New folder, Info and Delete (and Eject for the
    drive). Start pastes into the open folder while the copy runs in a thread, with its
    progress at the top; half-copied files are `.part` until whole. Deleting a game can
    take its saves, box art and video with it. `system` is read-only, and the card's own
    folders can't be renamed or deleted. Leaving Files rescans the library if games moved.
  - `ORA_USB=<folder>` stands in for a drive on a PC.

Everything moves on the v4 springs: snap (k 700, c 41), glide (k 600, c 49) and bounce
(k 900, c 30). Held D-pad repeats after 380 ms, then every 90 ms, then every 60 ms after a
second. When nothing moves, ora sleeps until the next input.

The made-up library has 422 generated games across seven consoles, with art painted in code.
A real library gets the same painted art until its box art arrives.

## Not yet

- **Interface:** the light theme and button maps.
- **Device:** sleep, updates, Bluetooth, touch, rumble, the fan profiles and video clips are
  built but not yet tried on the RP5.
- **Games:** core options, multi-disc switching, OpenGL cores (so N64), and switching
  between the speakers and the headphone jack.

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
| `src/store.rs` | `ora.conf` and `library.txt` |
| `src/share.rs`, `share.html` | The page that adds games over Wi-Fi |
| `src/update.rs` | Software updates from GitHub releases, into the other system partition |
| `src/retro.rs` | The libretro frontend: loads a core and runs it a frame at a time |
| `tools/testcore/` | A tiny libretro core for trying the frontend |
| `os/` | The Buildroot tree for the RP5 image ([os/README.md](os/README.md)) |
| `src/ui/` | The screens: `splash`, `home`, `library`, `detail`, `settings`, `keys` (the Wi-Fi keyboard), `play` (the game and Quick menu), `overlay` (sheets and the low battery alert) and `cards` (the settings cards they share) |
