# UI audit

Every screen, sheet, row and button binding as the code builds them at `e7573eb`. Each
entry has a U-id; `UI_PROPOSAL.md` maps every U-id to its new home. Feature ids (F-) are
from `FEATURE_INVENTORY.md`.

Legend for flags (§3): **JD** junk drawer · **CH** rows appended chronologically ·
**DUP** same setting in two places · **DEAD** unwired or misleading row · **JARGON** dev
language shown to users · **NAME** inconsistent naming · **SCOPE** global and per-game or
per-session mixed · **DEEP** more than 3 levels · **BURIED** per-session action buried in
settings · **ONCE** once-ever setup at top level · **CONFIRM** destructive without a
confirmation · **FOCUS** focus or back behaves inconsistently.

## 1. The tree

Depth counts from Home = 0.

```
Splash (no input)                                                       U-001  ui/splash.rs
Home  (depth 0)                                                         U-010  ui/home.rs
├─ Top bar
│  ├─ Settings  → Settings                                              U-011  ui/home.rs:249
│  └─ Power     → Power sheet                                           U-012  ui/home.rs:250
├─ Continue row (≤12 games)   A: launch (Resume if any) · X: Detail     U-013  ui/home.rs:251, :262
├─ Console row: Favorites · All games · <console>…  A: Library          U-014  ui/home.rs:257
├─ [empty library] Add games button (A) · Y Rescan                       U-015  ui/home.rs:646
│
├─ Library <shelf>  (1)                                                  U-020  ui/library.rs
│  ├─ grid: A Detail · Y Favorite · L1/R1 shelf · L2/R2 letter · B Home  U-021  ui/library.rs:170–255
│  └─ X  Options sheet  (2)                                              U-022  ui/overlay.rs:114
│     ├─ Sort by: Title / Year / Most played                             U-023  ui/overlay.rs:122
│     └─ Favorites only                                                  U-024  ui/overlay.rs:123
│
├─ Detail <game>  (from Continue X (1), Library A (2), Files A (4))      U-030  ui/detail.rs
│  ├─ Resume  /  Play                                                    U-031  ui/detail.rs:40, :75
│  ├─ Start over (only when a Resume point exists)                        U-032  ui/detail.rs:44
│  ├─ Favorite (toggle)                                                  U-033  ui/detail.rs:80
│  └─ More  → game sheet                                                 U-034  ui/overlay.rs:130
│     ├─ Load state  "<n> saves"  → toast only                           U-035  ui/overlay.rs:139, :373
│     ├─ Emulator   (info: core name)                                    U-036  ui/overlay.rs:140
│     └─ Delete game → "Delete this game?" Delete / Cancel               U-037  ui/overlay.rs:141, :180
│
├─ Game (playing)  (2–3)                                                 U-040  ui/play.rs
│  └─ Home → Quick menu                                                  U-041  ui/play.rs:686
│     ├─ Resume                                                          U-042  ui/play.rs:806
│     ├─ Save   → 8 slots (A, A again to overwrite)                      U-043  ui/play.rs:807, :877
│     ├─ Load   → Resume point + used slots                              U-044  ui/play.rs:808
│     ├─ Volume  slider (L/R)                                            U-045  ui/play.rs:740
│     ├─ Brightness slider (L/R)                                         U-046  ui/play.rs:740
│     ├─ Screen: Pixel perfect → Fit → Fill (A cycles)                   U-047  ui/play.rs:816
│     ├─ Settings → Settings (B returns here)                            U-048  ui/play.rs:821
│     └─ Quit (no confirm; writes Resume point)                           U-049  ui/play.rs:822, :969
│
└─ Settings  (1; 2 from the Quick menu)   L1/R1 tabs                     U-050  ui/settings.rs
   ├─ Display
   │  ├─ Brightness (slider)                                             U-051  ui/settings.rs:218
   │  ├─ Dim screen: 1 min / 2 min / 5 min / Never                       U-052  ui/settings.rs:224
   │  ├─ Sleep: 2 min / 5 min / 10 min / Never                           U-053  ui/settings.rs:230
   │  └─ Battery percentage (switch)                                     U-054  ui/settings.rs:236
   ├─ Sound
   │  └─ Volume (slider)                                                 U-055  ui/settings.rs:245
   ├─ Wi-Fi
   │  ├─ Wi-Fi (switch)                                                  U-056  ui/settings.rs:254, :378
   │  ├─ status row: Wi-Fi not found / Starting Wi-Fi / Looking for networks  U-057  ui/settings.rs:382–389
   │  ├─ <network> ×≤12: A joins (password → keyboard) or opens sheet    U-058  ui/settings.rs:397, :762
   │  │  └─ Network sheet (joined network)  (3)                          U-059  ui/overlay.rs:158
   │  │     ├─ IP address (info)                                         U-060  ui/overlay.rs:162
   │  │     └─ Forget this network (no confirm)                          U-061  ui/overlay.rs:163
   │  └─ Join other network → keyboard: name, then password             U-062  ui/settings.rs:410, :793
   ├─ Bluetooth
   │  ├─ Bluetooth (switch)                                              U-063  ui/settings.rs:258, :442
   │  ├─ status row: Starting Bluetooth / Looking for devices            U-064  ui/settings.rs:445–453
   │  └─ <device> ×≤12: Pair / Connect / Open                            U-065  ui/settings.rs:468, :780
   │     └─ Device sheet (connected)  (3)                                U-066  ui/bluetooth.rs:34
   │        ├─ Disconnect                                                U-067  ui/bluetooth.rs:37
   │        └─ Forget this device (no confirm)                           U-068  ui/bluetooth.rs:38
   ├─ Controls
   │  ├─ Stick moves focus (switch)                                      U-069  ui/settings.rs:263
   │  ├─ Stick dead zone (slider)                                        U-070  ui/settings.rs:268
   │  └─ Vibration (switch)                                              U-071  ui/settings.rs:274
   ├─ Performance
   │  ├─ Performance: Battery saver / Balanced / Max                     U-072  ui/settings.rs:280
   │  └─ Fan: Quiet / Auto / Cool                                        U-073  ui/settings.rs:286
   ├─ Storage
   │  ├─ microSD card (info: "38 GB free of 119 GB")                     U-074  ui/settings.rs:292
   │  ├─ Files → Files screen  (3)                                       U-075  ui/settings.rs:294
   │  ├─ Add games over Wi-Fi → Add games sheet (QR, address, progress)  U-076  ui/settings.rs:295, ui/addgames.rs
   │  ├─ Box art (task: "<n> of <m> games", Get)                         U-077  ui/settings.rs:296, ui/covers.rs:108
   │  ├─ Videos (task: "Not set up" / "<n> of <m> games", Get)           U-078  ui/settings.rs:297, ui/clips.rs:165
   │  ├─ ScreenScraper account → keyboard: user, then password           U-079  ui/settings.rs:298, ui/clips.rs:69
   │  ├─ Developer id → keyboard: id, then password                       U-080  ui/settings.rs:299, ui/clips.rs:69
   │  └─ Rescan games (action: "<n> games")                              U-081  ui/settings.rs:300, :808
   └─ System
      ├─ Console names: Americas / Europe / Japan                        U-082  ui/settings.rs:193
      ├─ Time zone (46 cities, L/R)                                       U-083  ui/settings.rs:199
      ├─ 24-hour clock (switch)                                          U-084  ui/settings.rs:205
      ├─ Date and time → sheet  (3)                                      U-085  ui/settings.rs:206, ui/overlay.rs:293
      │  ├─ Date (stepper ±1 day)                                        U-086  ui/overlay.rs:287
      │  ├─ Hour (stepper)                                               U-087  ui/overlay.rs:288
      │  └─ Minute (stepper)                                             U-088  ui/overlay.rs:289
      ├─ Software update (task: Check / Install / Restart / Try again)   U-089  ui/settings.rs:207, :907
      ├─ Version (info: "Build 30 · e7573eb")                            U-090  ui/settings.rs:208
      └─ Linux (info: kernel release)                                    U-091  ui/settings.rs:212

Files  (3 from Home via Settings › Storage)                              U-100  ui/files.rs
├─ Top: ORA card · USB drive · Games · Saves · Box art · Videos · BIOS   U-101  ui/files.rs:278
├─ Folder levels (4, 5, …): A/Right open · B/Left up · L1/R1 page        U-102  ui/files.rs:549
│  ├─ game file A → Detail (B returns to Files)                          U-103  ui/files.rs:629
│  ├─ picture A → viewer (L/R next) · video A → player · text A → reader U-104  ui/files.rs:645–680
│  ├─ Y mark / unmark                                                    U-105  ui/files.rs:597
│  ├─ X actions panel: Copy · Move · Rename · New folder · Info · Delete · Eject   U-106  ui/files.rs:775
│  ├─ Start paste · Select cancel (while a copy/move is pending)         U-107  ui/files.rs:609
│  ├─ Replace / Keep both dialog                                         U-108  ui/files.rs:1812
│  └─ Delete dialog (with "saves, art, video too" for games): Cancel / Delete   U-109  ui/files.rs:1041, :1853
└─ B at top → Settings (rescan if games changed)                         U-110  ui/files.rs:491

Overlays opened from anywhere
├─ Power sheet (Home top bar, power hold)                                U-120  ui/overlay.rs:148
│  ├─ Sleep                                                              U-121
│  ├─ Restart                                                            U-122
│  └─ Turn off                                                           U-123
├─ Low battery alert: Sleep / Keep going (in game: Save & Sleep / Keep playing)  U-124  ui/overlay.rs:169, :520
├─ Keyboard (password, network name, ScreenScraper ×4 fields, rename, new folder)  U-125  ui/keys.rs
├─ Add games sheet (also from the empty Home)                            U-126  ui/addgames.rs
├─ Volume HUD (volume keys)                                              U-127  ui/mod.rs:419
└─ Toasts                                                                U-128  ui/mod.rs:373

Global bindings (ui/mod.rs:401 `press`)
├─ Home: to Home; in a game, Quick menu open/close                       U-130
├─ Power short: Sleep                                                    U-131
├─ Power hold: Power sheet (Quick menu first in a game)                  U-132
├─ Volume ±                                                              U-133
├─ Touch: tap, tap again, drag, left-edge swipe = back                   U-134  ui/touch.rs
└─ Keyboard F3 visual battery saver · F4 fake 5% battery · F11 fullscreen U-135  main.rs, ui/mod.rs:486
```

Counts: 8 settings tabs, 27 static settings rows + dynamic Wi-Fi/BT rows, 6 sheets,
2 alerts, 8 Quick-menu tiles, 7 Files actions. Deepest reachable path: Home › Settings ›
Storage › Files › games › nes › <game> › Detail = depth 6–7 (Files is a browser, so depth
there is the folder tree's).

## 2. Per-screen notes

**Home.** Three bands (top bar, Continue, consoles). Focus starts on Continue[0]. First visit
to a band picks the item nearest the ring. Settings and Power share the top bar with the
clock pill, which isn't focusable. Hints: X Details + A Resume/Play on Continue, A Open
elsewhere (`ui/home.rs:573`).

**Library.** Hints: Y Favorite, X Options, B Back. The options sheet title is the shelf name;
Sort and Favorites-only are global, not per shelf, although the sheet is titled per shelf.

**Detail.** Buttons left to right, Left/Right only; Up/Down bump. Favorite is also Y in the
Library but not on Detail.

**Quick menu.** 5×4 tile grid, Up/Down return to the column focus came from. Always opens
on Resume.

**Settings.** One tab strip with 8 tabs, L1/R1 only (Left/Right adjust values); tab focus
resets to row 0 on every switch (`ui/settings.rs:661`). B returns to `From` (Home or Quick).

**Files.** Its own interaction model: Left = up, Right = open, L1/R1 page, Y mark, X actions,
Start paste, Select cancel. Opened only from Settings.

## 3. Findings

| # | Flag | Finding | Where |
|---|---|---|---|
| A-01 | **JD** | Settings › Storage mixes a status readout (card), a file manager, a sharing server, two downloaders, two credential editors and a maintenance action. Eight rows, five different intents. | U-074…U-081 |
| A-02 | **CH** | Storage grew in commit order: Add games (f715cb3/8b60d0b) → Box art (b612755) → Videos (9d14e5f) → ScreenScraper account / Developer id (1146a0b) → Files (0bc437a, inserted first). The two ScreenScraper rows only exist for Videos but sit beside it as peers. | U-075…U-080 |
| A-03 | **DUP** | Volume in Sound, Quick menu and the volume keys; Brightness in Display and Quick menu. Fine as shortcuts, but the Quick-menu copy is half-wired (A-04). | U-045/U-055/U-133, U-046/U-051 |
| A-04 | **DEAD** | Quick › Brightness updates the value but never applies it to the backlight; Quick › Volume and Brightness don't mark settings dirty (saved only on sleep/shutdown). | `ui/play.rs:740–760` vs `ui/settings.rs:716` |
| A-05 | **DEAD** | Detail › More › Load state can't load: it toasts "Start the game, then press Home". | U-035 |
| A-06 | **DUP / NAME** | "Battery saver" names two different things: Performance › Battery saver (CPU cap) and the visual saver (no blur), which only a keyboard F3 reaches. | U-072, U-135 |
| A-07 | **JARGON** | "Linux" (kernel release), commit hash in Version, "Developer id", "ScreenScraper", "Emulator: PCSX ReARMed", "microSD card" while Files calls it "ORA card", "IP address". | U-036, U-079, U-080, U-090, U-091, U-074/U-101 |
| A-08 | **NAME** | "Sleep" is both a timeout (Display › Sleep) and an action (Power › Sleep). "Dim screen" vs "Sleep" units differ (1/2/5 vs 2/5/10 min) with no shared wording. "Performance › Performance". "Forget this network" vs "Forget this device". "Rescan games" vs Home's "Rescan". | U-053, U-121, U-072 |
| A-09 | **SCOPE** | Quick menu › Screen mode is a per-session setting with no persistent home; Library "Sort by"/"Favorites only" are global but presented per shelf; Performance and Fan are global only (no per-game). | U-047, U-022, U-072/U-073 |
| A-10 | **BURIED** | Nothing per-session is buried in Settings today: save/load/screen are in the Quick menu. But Settings opened from the Quick menu shows Wi-Fi, Bluetooth, Storage and System, which a running game mostly blocks (Files and Rescan refuse with "Quit the game…"). | U-048, `ui/files.rs:259`, `ui/settings.rs:809` |
| A-11 | **ONCE** | Once-ever setup at top level: Time zone, 24-hour clock, Console names, Date and time, ScreenScraper account, Developer id. There is no first-boot flow, so a new card boots with UTC, 12-hour clock and no Wi-Fi, and the user has to find them. | U-082…U-088, U-079/U-080 |
| A-12 | **DEEP** | Files is 3 levels down (Home › Settings › Storage › Files) and then a folder tree; a game opened from Files is Detail at depth ≥5. The Date and time steppers, network and device sheets sit at depth 3. | U-075, U-085, U-059, U-066 |
| A-13 | **CONFIRM** | Forget this network and Forget this device act immediately. (Delete game, Files Delete and slot overwrite do confirm; Quit doesn't but loses nothing.) | U-061, U-068 |
| A-14 | **FOCUS** | Settings forgets the row on every tab switch; Detail always starts on its first button; Quick menu always on Resume (intended). *Corrected during U1:* Library already keeps focus per shelf (`lib.memory`), and back from Files already lands on the Files row (`files_leave` doesn't touch Settings' focus); both checked by screenshot. | `ui/settings.rs:661`, U-110 |
| A-15 | **FOCUS** | Two horizontal models in Settings: L1/R1 change tab, Left/Right change values, so a stick nudge on a slider changes a setting while scrolling. Files uses Left/Right for up/open instead. | U-050, U-102 |
| A-16 | **JD** | System mixes region, time, software update and version facts. | U-082…U-091 |
| A-17 | **NAME** | Sound tab holds one row; Performance tab holds two; Wi-Fi and Bluetooth are full tabs while Controls has three rows. Tab sizes reflect backend modules, not use frequency. | U-050 |
| A-18 | — | Power is reachable from Home's top bar and power-hold; Settings has no Power entry (fine). | U-012, U-132 |
| A-20 | **JARGON** | Empty-library hint "Y Rescan", Settings "Rescan games": "rescan" is an implementation word; the user intent is "I added games, show them". | U-015, U-081 |

### Settings that exist only as files or flags (not in the UI)

| What | Where | Note |
|---|---|---|
| Screen rotation | `ora.rotate=` in `loader/entries/1-ora.conf` | hardware quirk; not a user setting |
| Touch rotation | `ora.touch_rotate=` | same |
| ScreenScraper credentials | `system/screenscraper.txt` | also in UI |
| Saved Wi-Fi networks | `system/wpa_supplicant.conf` | Forget in UI |
| Boot log | OpenABL boot entry 2 | outside ora |
