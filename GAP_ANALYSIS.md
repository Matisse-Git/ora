# Gap analysis

What players get from the other systems on handhelds like the RP5 that they don't get from
ora yet, and which of those gaps are worth closing. ora's own features are in
`FEATURE_INVENTORY.md` (F-ids below); the design rules are in `UI_PROPOSAL.md`.

**How sure this is.** The comparison comes from the projects' documentation, release notes,
reviews and my own knowledge, not from running each one on an RP5. Every row has a
confidence. Builds change monthly, so treat "no" for another project as "not that I know of".
iiSU is an alpha, and reviewers say some of its announced features were mock-ups.

## 1. The field in one line each

| Project | What it is | Built on |
|---|---|---|
| **ROCKNIX** | Linux distribution for many ARM handhelds, SM8250 (RP5) included. ora's kernel patches come from it | EmulationStation + RetroArch + standalone emulators |
| **Batocera** | Linux distribution for PCs and ARM boards; the most complete menus | EmulationStation + RetroArch + standalones |
| **Knulli** | Batocera adapted to low-power handhelds (Anbernic H700 and similar) | as Batocera |
| **muOS** | Lightweight Linux firmware for low-power handhelds; its own menu | own frontend + RetroArch |
| **ES-DE** | A frontend, not an OS: runs on Windows, Linux, macOS, Android and launches installed emulators | own (EmulationStation fork) |
| **Daijishō** | Android frontend: platforms on a wheel, launches Android emulators | Android apps |
| **iiSU** | Android frontend in alpha, aimed at dual-screen handhelds; console-style look, RetroAchievements, social features | Android apps |

ora is different from all of them in one way that shapes this whole document: it is its own
libretro frontend (`retro.rs`) in one Rust process, not EmulationStation in front of
RetroArch. Everything RetroArch gives the others for free (rewind, shaders, cheats,
achievements, netplay, remapping), ora has to build. In return it has one menu instead of
two, a game that is two inputs from power, and a look nobody else has.

## 2. Feature matrix

✓ has it · ◐ partly · — doesn't · ? not sure. Confidence: H high, M medium, L low.

| Area | ora | ROCKNIX | Batocera / Knulli | muOS | ES-DE | Daijishō | iiSU | Conf. |
|---|---|---|---|---|---|---|---|---|
| Consoles that play on the RP5 | ◐ 6: NES, SNES, Genesis, GB/GBC, GBA, PS1 (F-51) | ✓ dozens, up to N64, DS, PSP, Dreamcast, GameCube on SM8250 | ✓ dozens | ◐ many; its devices are slower | ✓ whatever is installed | ✓ whatever is installed | ✓ whatever is installed | H/M |
| Hardware-rendered cores (GL/Vulkan) | — refused (F-50) | ✓ | ✓ | ✓ | n/a | n/a | n/a | H |
| Resume where you left off from power-on | ✓ two inputs (F-54) | ◐ auto-save/load per core option | ◐ same | ✓ content resume | — | — | ? | M |
| Save states with pictures | ✓ 8 slots (F-55) | ✓ | ✓ | ✓ | n/a | n/a | n/a | H |
| Fast-forward | — | ✓ | ✓ | ✓ | n/a | n/a | n/a | H |
| Rewind | — | ✓ | ✓ | ✓ | n/a | n/a | n/a | H |
| Shaders / LCD filters | ◐ sharp scaling only (F-57) | ✓ | ✓ | ✓ | n/a | n/a | n/a | H |
| Cheats | — | ✓ | ✓ | ✓ | n/a | n/a | n/a | H |
| RetroAchievements | — (the core API is stubbed: `ENV_SET_SUPPORT_ACHIEVEMENTS`) | ✓ | ✓ | ✓ | ? | — | ✓ | H/M |
| Netplay | — | ✓ | ✓ | ✓ (recent) | n/a | n/a | — | M |
| Button remapping, hotkeys | — (Home opens the menu) | ✓ | ✓ | ✓ | n/a | n/a | n/a | H |
| Per-game settings (emulator, screen, options) | — (screen mode is global) | ✓ | ✓ | ✓ per content | ✓ alt. emulator per game | ✓ per-game player | ? | H |
| Box art | ✓ libretro-thumbnails, no account (F-120) | ✓ scraper | ✓ scraper | ✓ | ✓ | ✓ | ✓ | H |
| Game facts (year, genre, players, description) | — real games show only the console | ✓ ScreenScraper and others | ✓ | ✓ | ✓ | ✓ | ◐ | H |
| Gameplay videos | ✓ ScreenScraper (F-121) | ✓ | ✓ | ? | ✓ | ? | ? | M |
| Favorites, recently played | ✓ (F-32, F-40) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | H |
| Search, custom collections | — | ◐ | ✓ | ◐ | ✓ | ◐ | ? | M |
| Themes | — one designed look | ✓ | ✓ | ✓ theme picker | ✓ | ✓ | ✓ per-console | H |
| Adding games | ✓ web page + QR over Wi-Fi, USB drive, on-device Files (F-119, F-122, F-123) | ◐ Samba, SSH, card | ✓ Samba, web manager | ✓ SFTP, Syncthing | n/a | n/a | n/a | M |
| Save sync / backup | — | ◐ | ◐ | ✓ Syncthing | n/a | ◐ via Android | ? | M |
| System updates over Wi-Fi | ✓ A/B, keeps the last system (F-118) | ✓ | ✓ | ✓ | n/a | n/a | n/a | H |
| Sleep and wake | ✓ pauses into the Quick menu (F-93) | ✓ | ✓ | ✓ | n/a | n/a | n/a | H |
| Bluetooth controllers and headphones | ✓ (F-115, F-117) | ✓ | ✓ | ◐ | n/a | n/a | n/a | M |
| Video out (USB-C to a TV) | — no handling in ora | ◐ some devices | ✓ | ◐ HDMI devices | n/a | n/a | n/a | M |
| PC games and ports (PortMaster) | — | ✓ | ◐ | ✓ | — | — | — | M |
| Touch UI | ✓ (F-78) | — | — | — | ◐ Android | ✓ | ✓ | M |
| Social, friends | — | — | — | — | — | — | ✓ | M |

## 3. Where ora is ahead

- **Power to game in two inputs**, with the Resume point written on Quit, sleep and power off.
  On the RetroArch-based systems, resuming depends on per-core auto-save options.
- **One menu.** In-game settings, saves and Settings are one Quick menu, not a frontend menu
  plus RetroArch's Quick Menu reached by hotkeys.
- **Adding games without a PC tool:** a web page with a QR code, then on-device file management.
- **A designed interface** with one focus, motion and touch, where the others are list menus
  or theme-dependent.

## 4. The gaps, ranked

Ranked by how much a player would miss it on the RP5 against what it costs ora. Effort is a
rough guess for ora's codebase.

| # | Gap | Why it matters | What it takes | Effort | Fit |
|---|---|---|---|---|---|
| G-1 | **Hardware-rendered cores** | The RP5's main reason to exist past PS1: N64, Dreamcast, PSP and DS need GL cores (mupen64plus-next, Flycast, PPSSPP) or are much better with them | `retro.rs`: `RETRO_ENVIRONMENT_SET_HW_RENDER` with a GLES context and FBO shared with ora's renderer; then the cores as packages and the console table rows (N64 is already mapped) | large | high |
| G-2 | **Fast-forward** | Expected everywhere; makes slow RPGs bearable | run the core N times per frame, drop audio; a Quick-menu tile or a held button | small | high |
| G-3 | **Game facts** | Detail shows only the console for real games; the layout is built for year, genre and a blurb | ScreenScraper already answers per game (`clips.rs` looks games up by CRC); store the text with the box art | medium | high |
| G-4 | **RetroAchievements** | Many players now expect it; ROCKNIX, Batocera, muOS and iiSU all have it | link rcheevos, log in from Settings (same keyboard as ScreenScraper), unlock toasts | medium | medium |
| G-5 | **Rewind** | Popular, cheap on 8/16-bit cores | ring buffer of states taken every few frames; hold a button | medium | medium |
| G-6 | **Per-game screen mode and core options** | Some games want Pixel perfect, others Fill; GB colours per game | per-game keys next to `library.txt`; Detail › More | small | high |
| G-7 | **Video out** | Docked play on a TV | KMS second connector, mode pick, sound over DP; hardware first | large | medium |
| G-8 | **LCD and CRT filters** | Handheld games look right with a grid | a few fixed GLES shaders in ora's renderer, a choice next to Screen | medium | medium |
| G-9 | **Save backup** | Saves live only on the card | copy `saves/` to a USB drive from Files, or a sync later | small–large | medium |
| G-10 | **Button remapping, hotkeys** | Some games need it; quick save/load without the menu | per-console map in Settings › Controls; Home + button combos | medium | medium |
| G-11 | **Search** | Big libraries | on-screen keyboard over the Library | small | low–medium |
| G-12 | **Cheats** | A minority want it | libretro cheat API, a list in Detail › More | medium | low |
| G-13 | **Netplay** | Rare on a handheld | — | large | low |

**Suggested order:** G-2 and G-6 first (small, felt at once), then G-3 (the Detail page is
waiting for it), then G-1 as its own project, because it decides which consoles ora can
ever have. G-4 and G-5 after that.

## 5. Not gaps (on purpose)

- **Themes.** ora has one designed look (v4 Glass). Themes would undo "one obvious focus".
  Reduce transparency (F-100) covers the accessibility side.
- **Exposing emulator internals** (RetroArch's menu, per-core option lists) as settings.
  Options that matter get a plain row on the game (G-6), not a menu of core keys.
- **PortMaster and PC ports.** A different product: scripts, compat layers and per-port
  controls. Not before G-1.
- **Social features** like iiSU's. They need accounts and servers ora doesn't have.

## Sources

- [iisu is shaping up to be the innovative emulation frontend of tomorrow, SteamDeckHQ](https://steamdeckhq.com/news/iisu-is-shaping-up-to-be-the-innovative-emulation-frontend-of-tomorrow/)
- [iiSU's latest update, Generation Amiga, 2026](https://www.generationamiga.com/2026/08/02/iisus-latest-update-is-a-major-upgrade-for-android-gaming-handhelds/)
- [iiSU presentation features, Android Authority](https://www.androidauthority.com/iisu-presentation-features-3619732/)
- [muOS Andromeda release, Retro Handhelds](https://retrohandhelds.gg/muos-andromeda-is-now-available-packed-with-more-than-1200-changes/)
- [muOS 2502.0 Pixie release notes](https://muos.dev/release/current/pixie)
- [muOS setup guide, Held Games](https://heldgames.com/guides/muos-setup-guide)
- ROCKNIX, Batocera, Knulli, ES-DE, Daijishō: their public documentation and my own
  knowledge, not re-checked for this document.
