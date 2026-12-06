# Refactor report

What each batch on `refactor/minimal` changed and what it measured. Baseline and batch
definitions are in `REFACTOR_PLAN.md`; hardware checks in `HARDWARE_TEST_CHECKLIST.md`.

## Running totals

| Metric | Baseline (build-30) | Now | Change |
|---|---|---|---|
| Card image (`ora-rp5.img.xz`) | 64.03 MB | 61.09 MB (Batches 0–12, run 47673156797) | −2.94 MB |
| System partition (squashfs) | 55.47 MB | 53.47 MB (build-59, Batches 0–12) | −2.00 MB |
| Kernel modules (installed) | 13.12 MB | 11.57 MB (Batches 8–10) | −1.55 MB |
| ffmpeg (installed) | 25.13 MB | 22.09 MB (Batch 12) | −3.04 MB |
| Installed root filesystem | unknown | 188.9 MB (Batch 0 `graph-size`) | first measurement |
| Rust, UI (`src/ui`) | 10,211 lines | 10,426 | +215 (U1 Forget dialogs, U5 Continue feature, U2's three new sheets, U3's Detail Saves, U4's tile) |
| Rust, backend (`src/*.rs`) | 9,152 lines | 9,237 | +85 (Batch 2's explicit console table and tests; Batch 4's shared fetch module and its tests) |
| Unit tests | 15 | 19 | +4 |
| Inputs from power to game | 2 | 2 | — |
| Boot to Home, idle RAM/CPU | not measured | logged from Batch 0 on; needs a boot on the RP5 | — |

Card image and squashfs come from CI artifacts; line counts from `git show <rev>:src/...`.

## Where the bytes are (Batch 0, `make graph-size`)

188.9 MB installed before squashfs compression. The ten largest:

| Package | MB | Biggest file |
|---|---|---|
| (files no package claims: ora's overlay, firmware, kernel modules' deps, locale) | 47.8 | — |
| ffmpeg | 25.1 | `libavcodec` 14.6 MB, `libavfilter` 4.5 MB |
| mesa3d | 20.3 | `libgallium` 19.8 MB (the freedreno driver and Mesa's shared code) |
| linux (modules) | 13.1 | — |
| libretro-genesis-plus-gx | 12.6 | the core itself (it bundles its CD/Sega CD code) |
| eudev | 11.5 | `hwdb.d` text: PCI 4.3 MB, OUI 3.2 MB, USB 1.5 MB |
| libopenssl | 6.8 | `libcrypto` 5.6 MB |
| toolchain (libc, libstdc++) | 5.9 | `libstdc++` 2.4 MB |
| util-linux | 5.7 | `libfdisk`, `libmount`, `libblkid` |
| libretro-gambatte | 4.8 | — |

New findings for later batches (not yet scheduled, recorded so they aren't lost):

- **eudev's hwdb source files, 9 MB.** `udevadm hwdb --update` compiles them into `hwdb.bin`
  at build time; the `.hwdb` text is only needed to rebuild it. Removing the text after the
  build (keeping `hwdb.bin`) would be a post-build step. Needs checking that Buildroot
  generates `hwdb.bin` (`BR2_PACKAGE_EUDEV_ENABLE_HWDB`) and that nothing runs
  `--update` on the device. Fits Batch 12 (asks first). *Resolved in Batch 12: never in
  the image.*
- **mesa's `libgallium`, 19.8 MB** is already freedreno only (the defconfig selects no
  other Gallium driver), so there is nothing to drop there.
- **ffmpeg, 25.1 MB** is already P-11 in Batch 12.

## Batches

### Batch 0 — Measure (`4ddf8b4`)

- ora logs `home ready at <s> s, rss <kB>, cpu <s>` when the splash hands over, and the same
  line as `running` every 10 minutes (`platform::log_stats`).
- `ora-session` writes `logs/idle.txt` (uptime, `free`, load, process list) 60 s after boot.
- `image.yml` runs `make graph-size`, writes sizes and the 25 largest packages to the run
  summary and uploads `size-stats`.

Checked: CI image build on the branch passed (run 47655958852, which also compiled ora for
Arm). Hardware: in the checklist, not yet confirmed.

### Batch 1 — Noise (`ed67f9b`)

Stale comments fixed (Bluetooth init script name, settings doc comments, a doc comment on the
wrong function), two stale `#[allow(dead_code)]` removed, README trimmed to a summary that
links to the docs. No behaviour change; `cargo check` clean.

### Batch 2 — One console table (`9d70fe6`)

`model::CONSOLES` holds, once per console: id, names by region, shape and colours, file
extensions, core file and title, thumbnail repos, ScreenScraper id. `files.rs`, `play.rs`,
`boxart.rs` and `clips.rs` read it through `model::spec()`. Removed the dead `"gbc"` arms in
the box art and clip lookups (no console has that id; Game Boy Color files are part of the
`gb` console and already used both thumbnail repos).

Checked: unit test `console_table_is_whole`; release build; 17 scripted screenshots identical
to the baseline except the clock; a PS1 game launched with the test core named as
PCSX ReARMed; an N64 game shows "There's no emulator for Nintendo 64 yet" as before.

### Batch 3 — Settings lists

- **R-01:** the 46 time zones and their 45 Wi-Fi countries were two parallel tables; now one
  `ZONES` table of (city, zone, country). A unit test checks every zone but UTC has a country.
- **R-02:** the Wi-Fi and Bluetooth tabs share `replace_tab` (rebuild the list, keep the focus
  on the same network or device by label) and `Card::waiting` (the spinner row). Removed the
  focus clamps after each rebuild: `replace_tab` is the only writer of those two tabs and
  always leaves the focus in range.

Checked: release build, 17 tests; 17 scripted screenshots identical to the baseline except the
clock and the live date row; with the stand-in backends, connecting "8BitDo Ultimate" (third
in the list) and joining "Harbor Guest" (third) both move the item to the top and the focus
moves with it; Time zone changed to Lisbon, `ora.conf` has `time_zone = Europe/Lisbon`, and a
restart shows Lisbon.

### U1 — Wiring fixes

- **B-01 / A-04:** Quick-menu Volume and Brightness go through `settings_changed`, like the
  Settings sliders: brightness is applied to the screen at once, and both are saved.
  Before, Brightness only moved the slider and neither marked `ora.conf` for saving.
- **B-04 / A-13:** "Forget this network" and "Forget this device" ask first, in the same
  dialog as Delete game (coral Forget, Cancel focused). Delete, Forget network and Forget
  device share `alert_ask`.
- **B-05 / A-14:** Settings keeps each tab's focused row across L1/R1. The other two parts
  of B-05 were already true and the audit was wrong about them: Library keeps focus per
  shelf (`lib.memory`), and back from Files lands on the Files row. Audit corrected.

Checked: release build, 17 tests; Quick menu Brightness −2 steps and Volume −1 step leave
`brightness = 50` and `volume = 55` in `ora.conf`; screenshots of both Forget dialogs, Cancel
(network still joined) and Forget (network forgotten); Display tab keeps "Dim screen" after
R1, R1, L1, L1; Library keeps "Ember Keep" (third) after R1, L1; back from Files on Files.

### U5 — Continue box art (new feature, your request)

Continue cards were the newest save's screenshot, or the box art when there was none, each
shaped to its picture. Now every card shows its box art, shaped to the cover (painted art keeps
the standard card). When the focus has rested on a card for 1 s on Home, that game's newest
save screenshot crossfades in over the art (400 ms), cropped to the card; moving the focus
fades it back out (180 ms) and the new card starts its own wait. Leaving Home (a game,
Detail, Settings, any sheet) resets it, so coming back always starts from box art. The
screenshot starts loading as soon as the card has the focus, so it's ready at 1 s.

Cost: while the 1 s wait runs, Home draws frames (as it already does for the 700 ms before
a clip starts), then goes idle again.

Checked: release build, 17 tests; the 17 baseline screenshots unchanged (the made-up library
has no save screenshots); with a test library (square PS1 cover, wide N64 cover, a save
screenshot for each): box art at 0.3 s, mid-crossfade at 0.9 s, screenshot at 2 s; after
Right, both cards box art at 0.3 s and the new card's screenshot at 2 s.

### CI after U5

Quick image on the branch (run 47658862132, commit `9623298`): ora built for Arm with no
warnings and was put into the last full image; card image artifact 64.03 MB. This image holds
batches 0–3, U1 and U5 and is the one to try the hardware checklist on.

### Batch 4 — Fetchers (R-03)

New `src/fetch.rs` holds what box art and gameplay clips had twice: the background job with
its progress (`Job`, `Progress`, `report`), the `.missing` list (`missing`, `save_missing`),
and the JSON and URL helpers (`strings_after`, `encode`), which clips used to import from
`boxart.rs`. In the UI, both Settings task cards go through `SettingsState::set_task` and both
finish toasts through `fetched_text`.

**Lines: about flat** (backend +18, UI −2; 22 of the added lines are the new module's tests).
The plan's estimate of 150–200 lines saved was wrong: what is left in each fetcher really
differs (GitHub index and name matching with symlink-following downloads, against
ScreenScraper lookups by CRC with quota errors that stop the run and an MP4 check), and so do
their start rules (art a little after going online; clips after art, and only with an
account). What the batch buys is one copy of each shared piece.

Checked: release build, 19 tests (new: `reads_json_and_encodes`, `keeps_the_missing_list`);
17 baseline screenshots unchanged; on the PC, with real downloads from GitHub: Settings ›
Storage › Box art › Get fetched "Super Mario World (USA)" and "Tetris (World) (Rev 1)" into
`art/snes/` and `art/gb/`, put a made-up game in `art/gb/.missing`, showed the progress bar
mid-run and "2 of 3 games" after; Get again asked about the made-up game and said "No box art
found"; Videos without an account still says "Not set up". Clip downloads were not tried (no
ScreenScraper developer account here).

### Batch 5 — Files dialogs (R-06): dropped

No code change. The plan was to move Files' confirm dialogs onto the shared alert "where the
shape is the same", and none is: Delete shows the file's thumbnail, an "also delete saves"
switch and side-by-side buttons; the name-clash dialog has side-by-side buttons; Info is a list
of facts. The shared alert is a title, a line and stacked buttons. Merging would change how
Files looks, which the batch ruled out. `DEAD_CODE.md` R-06 notes this.

### U2 — Settings regroup

Eight tabs become seven, grouped by what you're doing (`UI_PROPOSAL.md` U-051…U-091):

| Tab | Rows |
|---|---|
| Display & Sound | Brightness · Volume · Battery percentage |
| Wi-Fi | unchanged |
| Bluetooth | unchanged |
| Power | Performance · Fan · Dim screen after · Sleep after |
| Controls | Vibration · Stick moves focus · Stick dead zone |
| Games | Add games over Wi-Fi · Refresh library · Box art · Videos › · Console names · Files › |
| System | Software update · Date and time › · About › |

- **Videos** is a sheet: Get videos (with its progress), ScreenScraper login, ScreenScraper
  developer key. The Games row shows the progress or the last result.
- **Date and time** sheet now starts with Time zone and 24-hour clock, then the steppers.
- **About** sheet: Version, Commit (when the build has one), Linux kernel. The System row
  shows the version.
- **Files** row shows the microSD free space that the "microSD card" info row used to show.

Every one of the 27 old rows, and where it is now:

| Old | New |
|---|---|
| Display › Brightness, Battery percentage; Sound › Volume | Display & Sound |
| Display › Dim screen, Sleep | Power › Dim screen after, Sleep after |
| Wi-Fi tab, Bluetooth tab (switch, lists, Join other network) | unchanged |
| Controls › Stick moves focus, Stick dead zone, Vibration | Controls (Vibration first) |
| Performance › Performance, Fan | Power |
| Storage › microSD card | Games › Files (row value) |
| Storage › Files, Add games over Wi-Fi, Box art | Games |
| Storage › Videos, ScreenScraper account, Developer id | Games › Videos sheet |
| Storage › Rescan games | Games › Refresh library |
| System › Console names | Games |
| System › Time zone, 24-hour clock | System › Date and time sheet |
| System › Date and time, Software update | System |
| System › Version, Linux | System › About sheet |

The settings and `ora.conf` keys are unchanged: Time zone, 24-hour clock and the Videos rows
still live in `SettingsState` (as cards no tab shows) and the sheets read and set them there.

Checked: release build, 19 tests; screenshots of all seven tabs and the three sheets; Time
zone set to Dublin and 24-hour clock on from the Date and time sheet: `ora.conf` has
`time_zone = Europe/Dublin` and `clock_24h = on`, and a restart shows both; Videos sheet Get
without an account says "Not set up" as before.

### U3 — Remembered choices and Detail › Saves

- **B-02:** Quick menu › Screen is saved as `screen_mode` (`pixel_perfect`, `fit`, `fill`) and
  the next game, and the next boot, start in it. Default is still Fit.
- **B-06:** Display & Sound › **Reduce transparency** drives the visual saver (solid surfaces,
  no blur), saved as `reduce_transparency`. It was reachable only with a keyboard's F3, as
  "Battery saver", the same name as the Performance profile. F3 now flips this switch.
- **B-03 (option b):** Detail has a **Saves** button between Play (or Start over) and Favorite
  when the game has saves. It opens the same Load tiles as the Quick menu over the Detail
  backdrop (the panel fades out); A starts the game from that save, B goes back to Saves.
  More › "Load state", which only showed a toast, is gone; its saves count is what the button
  now opens. The Quick menu's Load is unchanged and uses the same code (`slots_*`).

Checked: release build, 19 tests; Screen set to Fill in a game, `ora.conf` has
`screen_mode = fill` and after a restart the Quick menu shows Fill; Reduce transparency on:
`reduce_transparency = on` and after a restart Home is solid; with the test core and a slot-1
save whose background is magenta, Detail › Saves › A starts the game on the magenta frame,
and Quick menu › Load › A loads it the same way; Detail without saves shows no Saves button;
the Home, Library, Power and Quick screenshots are unchanged.

### U4 — Performance in the Quick menu

The Quick menu gets a sixth row (`UI_PROPOSAL.md` U-041, the design pass done in place):

| Row | Before | After |
|---|---|---|
| 1 | Resume | Resume |
| 2 | Save · Load | Save · Load |
| 3–4 | Volume, Brightness | Volume, Brightness |
| 5 | Screen · Settings · Quit | Screen · **Performance** |
| 6 | — | Settings · Quit |

Performance is drawn like Screen (icon, the current profile, three dots) and A cycles Battery
saver → Balanced → Max. It sets the same stored setting as Settings › Power › Performance,
through `settings_changed`, so the profile applies at once and is saved. Settings and Quit
become wide tiles with the icon beside the label. Row heights went down (Resume 112→100,
Save/Load 176→144, sliders 96→80, gaps 24→20 between rows) so the grid still ends level with
the 4:3 picture beside it; columns are unchanged.

Checked: release build, 19 tests; screenshots of the Quick menu on Resume, Brightness,
Settings and Performance; A on Performance shows Max and `ora.conf` has `performance = 2`;
Down from Brightness reaches Screen, then Settings; Load's picture asked at its new height;
every other baseline screenshot unchanged.

### Batch 13 — Dev scaffolding gate (R-12): dropped

No code change. The made-up library is not PC-only: `Model::empty()` (a card with no games)
is built from it, and the device shows it when there is no games folder. Gating it, the
scripted screenshots and the F3/F4 keys behind a `dev` feature would make the device build
and the PC harness run different code, so the screenshots would stop vouching for the device,
to save about 40 KB of a 64 MB image. `DEAD_CODE.md` R-12 stays "keep".

### Batch 6 — Boot services

Batch 0's file list showed what Buildroot actually installs. Gone:

- **P-01** BusyBox `syslogd` and `klogd` (`S01syslogd`, `S02klogd`): nothing reads syslog;
  ora and the init scripts write to the logs folder. Off in `busybox.fragment`, which also
  drops the applets.
- **P-17 (new)** BusyBox `crond` (`S50crond`): no crontab exists. Off in `busybox.fragment`.
- **P-02** ifupdown's `S40network`: it only brought up `lo`; `S41wifi` now does that
  (`ip link set lo up`) first thing. `BR2_PACKAGE_IFUPDOWN_SCRIPTS` off.
- **P-03** the `ntpd -p pool.ntp.org` daemon from `S41wifi`: ora already runs `ntpd -n -q`
  each time it goes online and saves the offset. The daemon also corrected drift over
  long sessions; ora's sync on every reconnect covers that for a handheld.
- **P-16** `S12input`'s second `udevadm settle` (up to 5 s): `S10udev` has settled already
  and ora opens a gamepad that appears later (`ControllerDeviceAdded`).

Kept: `S01seedrng`, `S02sysctl`, `S11modules`, `S30dbus-daemon` (BlueZ and bluealsa need it).

Checked: nothing here builds on a PC; the next CI image build is the check, and its file list
must show no `S01syslogd`, `S02klogd`, `S50crond` or `S40network`. Hardware: in the checklist.

### Batch 7 — Bring-up logs behind one switch

`/usr/lib/ora/diagnostics.sh` decides whether the bring-up logs are written: `wifi.txt`'s
status and scan dump (P-04), `sound.txt`'s `aplay -l` and full mixer dump (P-05), and
`ora-session`'s 20 s `dmesg.txt`/`input.txt` (P-06). They are written with the "boot log"
entry (`ora.debug`) and, **for now, always** (`ALWAYS=yes`, your call while you test). Turning
them off later is that one line. What each script did (sound controls that failed, Wi-Fi
interface found or not) and `idle.txt` are written either way.

P-08 `wpa_cli` and P-09 `aplay` stay: the diagnostics still use them.

Checked: `sh -n` on every changed script; the switch tested with and without `ora.debug`
and `ALWAYS`. The CI image build and the hardware are the real checks.

### Batch 8 — Kernel: proven dead

`ora.fragment` turns off what a handheld never uses (C-01, C-02, C-03, C-05, C-08, C-09,
C-10, C-16): Xen and KVM, the virtio devices (block, net, console, RNG, PCI, MMIO,
balloon), NUMA, NFS client and server, netfilter (iptables, nftables, NAT), bridge, VLAN,
WireGuard, TUN, the XZ/LZO/zlib squashfs decompressors, the boot logo, `FB_EFI`, and the
modem remoteproc. Two changes from the plan, both found in the config:

- The virtio core stays: `REMOTEPROC` selects it, and the audio DSPs need remoteproc. Only
  the virtual-machine device drivers go.
- `SQUASHFS_XATTR` stays: it is a few KB and the root file system must mount.

`image.yml` now uploads the kernel's final `.config` (`kernel-config`), so what really got
turned off can be checked: an option that something else selects stays on whatever the
fragment says.

Checked: CI image build on the branch (below); the uploaded `.config` against the list above.
Hardware: the whole checklist section, since it's the kernel.

### Batch 9 — Kernel: likely dead

Off: hibernation (no swap partition, no `resume=` in either boot entry), audit, BPF syscalls,
profiling. SLUB debugging stayed on: this kernel only lets it change with `EXPERT`, so the
fragment line did nothing and was taken out (its checks are off at run time anyway).

Kept, and why:

- **Btrfs, F2FS, ISO9660 (C-04):** not dead. `usb.rs` mounts a USB drive by trying the
  kernel's own detection first (`mount` with no `-t`), so a drive in any built-in format
  mounts in Files today. Taking them out would drop that. You decided (2026-12-07) to keep
  them.
- **Swap and zram (C-06):** a future N64 or PSP core may want zram.
- **Debugfs, IKCONFIG, SysRq, perf events (C-07):** useful while the RP5 is brought up;
  `/proc/config.gz` is also how to confirm these batches on the handheld.

Checked: built in the CI image run after Batch 10 (together); the `kernel-config` artifact.

### Batch 10 — Other handhelds' kernel patches

None of these drivers' compatibles is in the RP5 devicetrees (`os/board/rp5/dts`):

| Item | Patch | Done |
|---|---|---|
| K-01 | 0047 AW88166 amp (AYN Odin 2) | patch removed; upstream driver off |
| K-03 | 0060 Mangmi Pocket Max joypad | patch removed (it adds the driver) |
| K-04 | 0061 AW200XX LED supply | patch removed; upstream driver off |
| K-05 | 0063 HL7139 charge pump (Mangmi) | patch removed |
| K-07 | 0065 Hynitron CST66xx touchscreen | patch removed |
| K-02 | 0057 Chipone ICNA35XX panel | **patch kept**, driver off: 0058 (the RP5's CH13726A panel) edits the same Kconfig and Makefile lines and might no longer apply |
| K-06 | 0064 Mangmi Air Y Pro panel | **patch kept**, driver off, same reason |
| K-09 | 0104 "Retroid Pocket 6 panel" | **kept, and not dead**: it adds `DRM_PANEL_VISIONOX_VTDR6130_COG`, the driver the RP5's Visionox panel runs on (`=y` in the config); 0105 and 0506 patch it after |
| K-08 | 0066/0067 PM8150L LCDB | **kept**: 0067 edits `pm8150l.dtsi`, which the RP5 includes; proving the dtb unchanged takes a second build to compare |

The five removed patches touch no file any later patch touches, so the rest still apply in
the same order.

Checked: CI image builds on the branch. Batch 8 (run 47664924490) and Batches 9–10 (run
47668323478) both passed, and their `kernel-config` artifacts show every option above off,
except `SLUB_DEBUG`. The panel, speaker (WSA881x), suspend, zram, debugfs and the
Btrfs/F2FS/ISO9660 options are unchanged. Card image: 63.93 MB (main, Batches 0–7) →
62.94 MB (Batch 8) → 62.52 MB (Batches 9–10). Kernel modules: 13.12 → 11.57 MB.
Merged to main as `7b33444`.

### Batch 12 — Package trims

- **P-10 util-linux: dropped.** On the first boot, `S20storage` formats the ORA partition
  when `blkid` doesn't report a `TYPE=`. Without util-linux, BusyBox's `blkid` answers, and
  whether it recognises exFAT depends on its build options. If it doesn't, a card full of
  games could be reformatted. ~2 MB isn't worth that.
- **P-12 tz list: dropped.** Buildroot limits tzdata by region file, and ora's 46 zones span
  every inhabited continent. Pruning zone by zone needs a second copy of the zone list
  outside `ZONES`, the kind of duplicate Batch 3 just removed.
- **P-11 ffmpeg: done.** Every decoder, demuxer, parser and filter stays, so any clip that
  plays now still plays. Encoders are limited to `rawvideo pcm_s16le`, muxers to
  `rawvideo pcm_s16le` (ffmpeg names the `s16le` format's muxer `pcm_s16le`; the first
  build used `s16le`, matched nothing, and the CI check caught clips losing their sound), protocols to `file pipe`, and input/output devices are off: ora only
  writes raw frames and raw PCM to a pipe (`video.rs`). A new CI step (`check-ffmpeg.sh`)
  runs the built Arm `ffmpeg` under qemu with ora's exact arguments for the looping clip,
  the whole clip, its sound and a still picture, on a test MP4 (H.264 + AAC) and a PNG, and
  fails the build if any writes too little. Its first run failed on the sound (the muxer
  name above); after the fix all four pass (run 47673156797). ffmpeg installed: 25.13 →
  22.09 MB; card image 62.52 → 61.09 MB.
- **eudev hwdb text (9 MB in Batch 0): never in the image, nothing to do.** Buildroot
  2026.11's eudev recipe compiles `hwdb.bin` into `/usr/lib/udev` at target-finalize, and
  its top-level `Makefile` (`ROOTFS_RM_HWDB_DATA`, a rootfs pre-command hook) deletes
  `/etc/udev/hwdb.d` and `/usr/lib/udev/hwdb.d` before any filesystem image is made. The
  size stats are collected before that hook, which is why the 9 MB showed up there. The
  CI summary now lists every `hwdb` path in the squashfs, so a change would show.
