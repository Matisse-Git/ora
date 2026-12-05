# ora

A console operating system for the Retroid Pocket 5. The handheld boots straight into ora's
own interface (no Android, no desktop), in the spirit of a console's system software.
"ora" is a working name.

- **Interface:** Rust and SDL2, drawn from the v4 "Glass" design. It runs on Windows for
  development and on the handheld through KMS/DRM.
- **System (next):** a Buildroot image with a mainline kernel, the RP5 device tree, BusyBox
  init, and ora started full screen. It is built in the cloud by GitHub Actions.
- **Games (after that):** libretro cores hosted inside ora.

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
| F11 | Fullscreen |

`ORA_FPS=1` prints frame times each second.

### Screenshots without touching the keys

```powershell
cargo run --release -- --1x --press Down,Right,A --shot out/library.png
```

This presses each button 300 ms apart, waits for every animation to settle, saves the frame and
quits.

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
- **Everywhere**
  - The status pill, hint bar and toasts.
  - One focus ring that glides between items on the v4 springs.
  - Battery saver.

Everything moves on the v4 springs: snap (k 700, c 41), glide (k 600, c 49) and bounce
(k 900, c 30). Held D-pad repeats after 380 ms, then every 90 ms, then every 60 ms after a
second. When nothing moves, ora sleeps until the next input.

The library is made up: 422 generated games across seven consoles, with art painted in code.

## Not yet

- **Next screens:** Settings, the Quick menu, the boot splash, and the low battery and empty
  states.
- **Device:** the Buildroot image, kernel patches and device tree, and the cloud build.
- **Games:** starting them at all; that comes with libretro.

## Art

- **Game art:** painted in `src/art.rs` for now.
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
| `src/model.rs` | The library |
| `src/ui/` | Home, Library and game detail |
