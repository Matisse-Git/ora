# UI proposal

A deliberate information architecture for ora, built from `UI_AUDIT.md`. Nothing is
implemented until you approve it. Every U-id from the audit appears in the mapping (§4);
nothing is dropped. The v4 "Glass" look, the single focus ring and the card components stay
as they are: this is about *where things live*, not how they look.

## 1. Principles

1. **Boot to game in ≤3 inputs.** Today it's 2 (power, A on the first Continue card). Keep it.
2. **Player surface vs system surface.** Home, Library, Detail, the game and its Quick menu
   are the player surface: things you do with games. Settings is the system surface: how the
   machine behaves. Neither reaches into the other except by one explicit door (Settings from
   the Quick menu, game pages from Files).
3. **The Quick menu owns the session.** Save, load, picture mode, performance, quit: anything
   that matters *for this game, now*. Settings owns what persists. A Quick-menu control that
   changes a persistent value (volume, brightness, performance) is a shortcut to the same
   value, never a second copy with its own rules.
4. **Group by intent, not by module.** "I want to connect headphones", "I added games",
   "the screen is too bright", not `wifi.rs`, `bt.rs`, `boxart.rs`.
5. **Order by frequency.** Within a tab, the row you touch most comes first. Tabs run from
   most to least used.
6. **Human names.** Words a player would use. Implementation words (Linux, commit,
   developer id, rescan) live only in an About or advanced sheet.
7. **Depth ≤ 3 outside advanced sheets.** Counted as Home = 0, Settings = 1, a tab = 2,
   a sheet or sub-screen = 3. Text entry, confirmations and the Files folder tree don't
   count (the keyboard is an input method; folders are data).
8. **Destructive actions confirm.** Forget, delete, erase: a dialog with Cancel focused.
9. **Focus memory everywhere.** Coming back to a screen lands where you left it.
10. **Standing rule.** A new feature never becomes "one more row at the bottom". It gets a
    home in this tree, with a one-line reason, added to this document in the same commit.
    If no home fits, the tree changes first.

## 2. The proposed tree

Changes from today are marked: **[moved]**, **[renamed]**, **[new home]** (an existing
feature that had no on-device entry), **[fixed]** (exists but was unwired), **[new]**
(small additions the principles require: confirmations, an About sheet). No feature is
added beyond those.

```
Home (0)
├─ Top bar: Settings · Power
├─ Continue row          A play/resume · X details · box art; the focused card fades to
│                        its newest save screenshot after 1 s (B-09)
├─ Console row           Favorites · All games · consoles
│
├─ Library <shelf> (1)   A details · Y favorite · L1/R1 shelf · L2/R2 letter
│  └─ X Options (2)      Sort by · Favorites only
│
├─ Detail <game> (1–2)   Resume | Play · Start over · Favorite · More
│  └─ More (2–3)
│     ├─ Saves                         [fixed] Resume point and slots; A starts from it (placement: §6.1)
│     ├─ Emulator (info)
│     └─ Delete game  → confirm
│
└─ Game → Quick menu (session)
   ├─ Resume
   ├─ Save · Load
   ├─ Volume
   ├─ Brightness                       [fixed] applies at once and is saved
   ├─ Screen: Pixel perfect / Fit / Fill   [fixed] remembered
   ├─ Performance: Battery saver / Balanced / Max   [moved: shortcut to the setting]
   ├─ Settings
   └─ Quit

Power (sheet, from Home's top bar or holding power)
├─ Sleep · Restart · Turn off

Settings (1)  — tabs on L1/R1, most used first
├─ Display & Sound (2)                 [renamed: Display + Sound merged]
│  ├─ Brightness
│  ├─ Volume                           [moved from Sound]
│  ├─ Battery percentage
│  └─ Reduce transparency              [new home for the F3-only visual battery saver]
├─ Wi-Fi (2)
│  ├─ Wi-Fi · networks · Join other network
│  └─ <joined network> (3): IP address · Forget network → confirm   [new confirm]
├─ Bluetooth (2)
│  ├─ Bluetooth · devices
│  └─ <connected device> (3): Disconnect · Forget device → confirm   [new confirm]
├─ Power (2)                           [renamed from Performance; gathers power rows]
│  ├─ Performance: Battery saver / Balanced / Max
│  ├─ Fan: Quiet / Auto / Cool
│  ├─ Dim screen after: 1 / 2 / 5 min / Never     [moved from Display, renamed]
│  └─ Sleep after: 2 / 5 / 10 min / Never         [moved from Display, renamed]
├─ Controls (2)
│  ├─ Vibration                         [reordered: most used first]
│  ├─ Stick moves focus
│  └─ Stick dead zone
├─ Games (2)                           [new tab: everything about the library, from Storage and System]
│  ├─ Add games over Wi-Fi (3: sheet)
│  ├─ Refresh library                  [renamed from Rescan games]
│  ├─ Box art: "<n> of <m> games" · Get
│  ├─ Videos (3: sheet)                [moved: Videos + its two account rows become one sheet]
│  │  ├─ Get videos: "<n> of <m> games"
│  │  ├─ ScreenScraper login
│  │  └─ ScreenScraper developer key
│  ├─ Console names: Americas / Europe / Japan   [moved from System]
│  └─ Files: "<free> free" (3: screen)          [moved from Storage; free space shown here]
└─ System (2)
   ├─ Software update
   ├─ Date and time (3: sheet)         [moved: time zone and 24-hour join it]
   │  ├─ Time zone
   │  ├─ 24-hour clock
   │  └─ Date · Hour · Minute
   └─ About (3: sheet)                 [new home for version facts]
      ├─ Version: Build 30
      ├─ Commit
      └─ Linux kernel
```

Tabs go from 8 to 7, static Settings rows from 27 to 22 plus the dynamic lists, no
setting is more than one sheet away, and every tab has 3–6 rows.

### Why this order

- **Display & Sound first:** the two things people adjust most, and the merge ends a tab
  with one row.
- **Wi-Fi and Bluetooth next:** connecting headphones or a controller is the most common
  reason to open Settings on a handheld after the first day.
- **Power** before Controls: fan and performance are tuned per game; controls rarely.
- **Games** before System: adding games and art happens weekly; updates and the clock rarely.
- **System last:** once-ever and rarely-touched things (clock, about) sink to the bottom,
  inside sheets, so they stop crowding the top level (A-11, A-16).

## 3. Behaviour changes that come with the tree

| # | Change | Fixes | Notes |
|---|---|---|---|
| B-01 | Quick-menu Volume, Brightness and Performance go through the same path as Settings (`settings_changed`): applied at once, saved after 1 s | A-03, A-04 | bug fix; no new setting |
| B-02 | Screen mode is saved (`screen_mode` in `ora.conf`), and used for the next game | A-09 | new conf key; default stays Fit |
| B-03 | Detail › More › Saves lists the Resume point and slots (same tiles as the Quick menu's Load); A launches the game and loads that state | A-05 | reuses `slots_*`; or, if you prefer, the row becomes an info row "<n> saves" and loading stays in the Quick menu |
| B-04 | Forget network / Forget device ask first, Cancel focused | A-13 | uses the existing alert |
| B-05 | Settings keeps each tab's focused row across L1/R1 and across visits; back from Files lands on the Files row; Library keeps focus per shelf | A-14 | the last two were already true (found in U1); only the Settings change was needed |
| B-06 | "Reduce transparency" switch drives the existing visual saver (`App::saver`), saved as `reduce_transparency`; F3 still toggles it on a PC | A-06 | the Performance profile named "Battery saver" keeps its name; the visual one gets the Apple-style name, so the two no longer collide |
| B-07 | Time zone and 24-hour clock sheets apply as they do today (`settings_changed` cases move with them) | — | |
| B-08 | `ora.conf` keys stay as they are; only `screen_mode` and `reduce_transparency` are added | — | no migration needed |
| B-09 | Continue cards show box art (card shaped to the cover). When the focus has rested on a card for 1 s on Home, its newest save screenshot (Resume point or slot) crossfades in over the art, cropped to the card; moving the focus or leaving Home fades it back | — | added 2026-12-06 at your request (U5); no setting, no conf key |

Open questions for you are collected in §6.

## 4. Old → new mapping (every U-id)

| U-id | Today | Proposed home | Why |
|---|---|---|---|
| U-001 | Splash | unchanged | |
| U-010 | Home | unchanged | the player surface works; 2 inputs to play |
| U-011 | Home › Settings | unchanged | |
| U-012 | Home › Power | unchanged | |
| U-013 | Continue row (A, X) | unchanged; box art, save screenshot after 1 s | B-09 |
| U-014 | Console row | unchanged | |
| U-015 | Empty Home: Add games, Y Rescan | unchanged; hint renamed "Refresh" | A-20 naming |
| U-020 | Library | unchanged | |
| U-021 | Library bindings | unchanged; focus kept per shelf | B-05 |
| U-022 | Library › Options sheet | unchanged | per-session view choice, belongs with the grid |
| U-023 | Sort by | unchanged | |
| U-024 | Favorites only | unchanged | |
| U-030 | Detail | unchanged | |
| U-031 | Resume / Play | unchanged | |
| U-032 | Start over | unchanged | |
| U-033 | Favorite | unchanged | |
| U-034 | More sheet | unchanged | |
| U-035 | More › Load state (toast only) | More › **Saves**, wired | B-03, A-05 |
| U-036 | More › Emulator | unchanged | it's the game's fact, kept with the game |
| U-037 | More › Delete game | unchanged (already confirms) | |
| U-040 | Game | unchanged | |
| U-041 | Quick menu | unchanged, plus Performance tile | principle 3 |
| U-042 | Quick › Resume | unchanged | |
| U-043 | Quick › Save | unchanged | |
| U-044 | Quick › Load | unchanged | |
| U-045 | Quick › Volume | unchanged, saved properly | B-01 |
| U-046 | Quick › Brightness | unchanged, applied and saved | B-01, A-04 |
| U-047 | Quick › Screen | unchanged, remembered | B-02 |
| U-048 | Quick › Settings | unchanged | the one door from session to system |
| U-049 | Quick › Quit | unchanged | loses nothing, so no confirm |
| U-050 | Settings, 8 tabs | Settings, 7 tabs | §2 |
| U-051 | Display › Brightness | Display & Sound › Brightness | |
| U-052 | Display › Dim screen | Power › Dim screen after | power-saving intent; "after" names a timeout |
| U-053 | Display › Sleep | Power › Sleep after | A-08: timeout vs action |
| U-054 | Display › Battery percentage | Display & Sound › Battery percentage | what the screen shows |
| U-055 | Sound › Volume | Display & Sound › Volume | one-row tab merged |
| U-056 | Wi-Fi switch | unchanged | |
| U-057 | Wi-Fi status row | unchanged | |
| U-058 | Networks | unchanged | |
| U-059 | Network sheet | unchanged | |
| U-060 | IP address | unchanged | the one technical fact a user may need (sharing page) |
| U-061 | Forget this network | **Forget network**, confirms | A-13, A-08 |
| U-062 | Join other network | unchanged | |
| U-063 | Bluetooth switch | unchanged | |
| U-064 | Bluetooth status row | unchanged | |
| U-065 | Devices | unchanged | |
| U-066 | Device sheet | unchanged | |
| U-067 | Disconnect | unchanged | |
| U-068 | Forget this device | **Forget device**, confirms | A-13, A-08 |
| U-069 | Stick moves focus | Controls, 2nd | frequency |
| U-070 | Stick dead zone | Controls, 3rd | |
| U-071 | Vibration | Controls, 1st | most toggled |
| U-072 | Performance › Performance | Power › Performance (+ Quick-menu shortcut) | A-08 tab/row name clash; principle 3 |
| U-073 | Performance › Fan | Power › Fan | |
| U-074 | Storage › microSD card (info) | Games › Files row value ("38 GB free") | A-01; free space matters when adding games |
| U-075 | Storage › Files | Games › Files | A-01 |
| U-076 | Storage › Add games over Wi-Fi | Games › Add games over Wi-Fi (first row) | most used library action |
| U-077 | Storage › Box art | Games › Box art | |
| U-078 | Storage › Videos | Games › Videos sheet › Get videos | A-02 |
| U-079 | Storage › ScreenScraper account | Games › Videos › **ScreenScraper login** | A-02, A-07: only Videos needs it |
| U-080 | Storage › Developer id | Games › Videos › **ScreenScraper developer key** | A-07 |
| U-081 | Storage › Rescan games | Games › **Refresh library** | A-20 |
| U-082 | System › Console names | Games › Console names | how the library is labelled |
| U-083 | System › Time zone | System › Date and time › Time zone | A-11 once-ever |
| U-084 | System › 24-hour clock | System › Date and time › 24-hour clock | A-11 |
| U-085 | System › Date and time | System › Date and time (now holds the three above) | |
| U-086 | Date | unchanged, inside the sheet | |
| U-087 | Hour | unchanged | |
| U-088 | Minute | unchanged | |
| U-089 | System › Software update | System, first row | most used System action |
| U-090 | System › Version | System › About › Version ("Build 30") + Commit | A-07 |
| U-091 | System › Linux | System › About › Linux kernel | A-07 |
| U-100 | Files | Settings › Games › Files | |
| U-101 | Files top | unchanged | |
| U-102 | Folder bindings | unchanged | Files keeps its own browser model (Left up / Right open is right for a tree) |
| U-103 | Game → Detail | unchanged | |
| U-104 | Viewers | unchanged | |
| U-105 | Y mark | unchanged | |
| U-106 | X actions | unchanged | |
| U-107 | Start paste / Select cancel | unchanged | |
| U-108 | Replace / Keep both | unchanged | |
| U-109 | Delete dialog | unchanged | |
| U-110 | B at top → Settings | unchanged; focus on the Files row | B-05 |
| U-120 | Power sheet | unchanged | |
| U-121 | Sleep | unchanged | |
| U-122 | Restart | unchanged | |
| U-123 | Turn off | unchanged | |
| U-124 | Low battery alert | unchanged | |
| U-125 | Keyboard | unchanged | |
| U-126 | Add games sheet | unchanged | |
| U-127 | Volume HUD | unchanged | |
| U-128 | Toasts | unchanged | |
| U-130 | Home button | unchanged | |
| U-131 | Power short | unchanged | |
| U-132 | Power hold | unchanged | |
| U-133 | Volume keys | unchanged | |
| U-134 | Touch | unchanged | |
| U-135 | F3 / F4 / F11 | unchanged; F3 also reachable as Display & Sound › Reduce transparency | B-06 |

Every U-id from the audit is in this table: 0 orphaned, 0 dropped.

## 5. How others structure this (for reference)

From documentation and my own knowledge, not checked against current builds; confidence noted.

| Project | Structure | What ora takes / avoids | Confidence |
|---|---|---|---|
| **ES-DE** | Start opens one main menu: Scraper, UI Settings, Sound, Input Device, Game Collection, Other Settings, Utilities, Quit. Per-game options from a game's own menu. Settings lists are long and flat. | Takes per-game actions on the game (Detail › More). Avoids the long flat "Other Settings" drawer. | high |
| **Batocera** | Main menu: System Settings, Games Settings (global emulator options, shaders, ratio), Controller & Bluetooth, UI Settings, Sound, Network, Scraper, Updates & Downloads, Quit. Per-system and per-game "Advanced options" from the game list. | Takes "Controller & Bluetooth" as a user intent. Avoids exposing emulator options as a top-level tab. | medium–high |
| **ROCKNIX** | EmulationStation-based, Batocera-like main menu; System Settings holds performance (CPU governor), and per-game advanced options hold emulator, core and shaders. In-game, RetroArch's own Quick Menu via hotkeys. | Takes per-game performance as a future idea (Gap analysis). Avoids two in-game menus (frontend + RetroArch). | medium |
| **muOS** | Main menu: Explore Content, Favourites, History, Applications, Information, Configuration, Reboot, Shutdown. Configuration has General, Wi-Fi, Web services, Themes, Custom options. Core per content from a context menu. | Takes Power actions as their own short list. Avoids "Applications" and "Custom" drawers. | medium |
| **Knulli** | Batocera-based, similar menu to Batocera with handheld-specific power items. | as Batocera | medium |
| **Daijishō** | Android launcher: platforms on a wheel; Settings has Platforms (player per platform), Appearance, Library; per-game player override on long-press. | Takes overrides living on the game, not in global settings. | medium |
| **iiSU** | Android console-style launcher (2025); system carousels and per-console theming. Its settings structure is not something I can describe reliably. | — | low |
| **Nintendo Switch** (reference) | System Settings: one category list (Internet, Data Management, Sleep Mode, Controllers & Sensors, TV Output, System…); Quick Settings by holding Home (brightness, volume, sleep). | Takes the split between a quick panel and System Settings, and the plain category names. | high |

## 6. Decisions for you

1. **B-03 Detail › Saves:** three options.
   (a) Wire the More › Saves row to open the slot picker. Simple, but from the Library that
   picker is depth 4 (Library 1 › Detail 2 › More 3 › picker 4), one past the rule.
   (b) **Recommended:** move it out of More to a Detail button, "Saves", shown only when the game
   has saves (Resume · Start over · Saves · Favorite · More). The picker is then depth 3 and
   one input closer. It adds a button to the v4 Detail layout, so it needs a design pass.
   (c) Make it an info row ("3 saves") and keep loading in the Quick menu only.
2. **Quick-menu Performance tile (U-041):** it needs a slot in the 5×4 grid; I'd split the
   bottom row into Screen · Performance · Settings · Quit. This changes the v4 layout, so it
   needs a pass on the design artifact first. Alternatively keep Performance in Settings only.
3. **Reduce transparency (B-06):** give the visual saver this row, or leave it keyboard-only?
4. **Games tab name:** "Games" vs "Library". I chose "Games" because Library is already a
   screen name on the player side.
