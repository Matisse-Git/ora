# Refactor plan

Ordered batches, lowest risk first. Each batch is one commit on `refactor/minimal`, builds on
its own, and is reverted if its build or checks fail. Code batches and UI batches are separate.
Inputs: `DEAD_CODE.md` (D-ids), `UI_AUDIT.md` (A-ids), `UI_PROPOSAL.md` (B-ids, U-ids),
`FEATURE_INVENTORY.md` (F-ids).

## 1. Baseline (before any change)

| Metric | Value | Source |
|---|---|---|
| Card image (`ora-rp5.img.xz`) | **64.0 MB** | measured, release build-30 |
| System partition (`system.squashfs`, zstd) | **55.5 MB** of 768 MB | measured, build-30 |
| Kernel `Image` | **28.3 MB** (uncompressed arm64 Image) | measured, build-30 |
| Devicetrees (`dtbs.tar`) | 0.29 MB | measured |
| Kernel config | 1,942 `=y`, 264 `=m` | `linux.config` |
| Kernel patches | 61 files, 14.0k lines | `os/board/rp5/linux/patches` |
| Buildroot packages selected | 53 `BR2_PACKAGE_` lines (the full list with dependencies: unknown, see Batch 0) | defconfig |
| Init scripts | 8 ora (`S12input` … `S42bluealsa`) + Buildroot's (expected: `S01syslogd`, `S02klogd`, `S02sysctl`, `S10udev`, `S30dbus`, `S40bluetoothd`, maybe `S40network`, `S01seedrng`): unverified | overlay; Buildroot |
| Long-running processes at idle (expected) | ~12: init, udevd, dbus-daemon, bluetoothd, bluealsa, wpa_supplicant, udhcpc, ntpd, syslogd, klogd, ora-session (+ its sync loop), ora | from the scripts; unverified |
| Boot to Home | **not measured**. By the code: 1.4 s minimum splash after ora starts, plus up to 5 s of `udevadm settle` in `S12input`, plus a full games scan | `ora.txt` logs the uptime when ora starts: the line `--- <s> s: starting ora` gives the first real number |
| Idle RAM / CPU | **not measured** | needs the handheld (Batch 0 adds a log line) |
| Inputs from power to game | **2** (power, A) | `ARCHITECTURE.md` §8 |
| Rust | 19,363 lines (UI 10,211, backend 9,152); `cargo check` 0 warnings on Windows | measured |
| CI | full image ~30 min incremental (~1 h clean); quick image ~5 min | run 47633421668; README |

The numbers I couldn't measure need either your card's `logs/ora.txt` and `dmesg.txt` from a
boot, or Batch 0. If you send me those two files, I'll fill the boot row before Batch 1.

## 2. How each batch is checked

- **Every batch:** `cargo check` and `cargo build --release` on Windows; scripted screenshots
  of the screens it touches (`--press … --shot`), compared before and after; the inventory
  and the old→new mapping re-checked for anything the batch touches.
- **Batches that touch `os/` or need the image:** the CI image build on the branch. Today the
  workflows run only on pushes to `main` or by hand. **This needs your OK:** I'd push
  `refactor/minimal` and start `image.yml` / `ora.yml` on it with `workflow_dispatch`. The
  publish steps only run on `main`, so no release or OTA update is made from the branch.
- **Metrics after every batch** go into `REFACTOR_REPORT.md` (image, squashfs, Image, LOC,
  plus boot and RAM once Batch 0 gives us numbers).
- **Hardware checks** go into `HARDWARE_TEST_CHECKLIST.md` per batch. I never mark them
  passed.

## 3. Batches

### Batch 0 — Measure (no behaviour change)

| Change | Why |
|---|---|
| CI: run Buildroot's `make graph-size` after the build and attach `package-size-stats.csv` and `file-size-stats.csv` to the run; print the squashfs and Image sizes to the step summary | per-package sizes for P-10/P-11 and every later batch |
| ora: log `home ready at <uptime> s` when the splash hands over, and every 10 min `rss <kB>` and CPU time from `/proc/self/stat` | boot-to-Home and idle RAM/CPU from `ora.txt` |
| `ora-session`: also write `ps`/`free` to `logs/idle.txt` once, 60 s after boot | process list and system RAM |

Risk: none to features. Hardware check: read the new log lines.

### Code batches

| # | Batch | Items | Risk | Verify |
|---|---|---|---|---|
| 1 | **Noise** | R-07 stale `allow`s, R-08/R-09/R-10 stale comments, D-01 README trim, D-02 status moves to the checklist | none | `cargo check` |
| 2 | **One console table** | R-05: `model.rs` owns id, names by region, extensions, core file, core title, thumbnail repos, ScreenScraper id; `play.rs`, `boxart.rs`, `clips.rs` read it. `S20storage` keeps its own folder list (shell) with a comment pointing at the table | low | unit tests on the table; launch each console with testcore; box art and clip lookups unchanged |
| 3 | **Settings lists** | R-01 one zone table; R-02 shared "dynamic list keeps focus by label" for Wi-Fi and Bluetooth | low | Wi-Fi and BT tabs with the fake backends; time zone round trip in `ora.conf` |
| 4 | **Fetchers** | R-03: box art and clips share download, `.missing`, progress and the Settings task card | medium | fake-online runs (`ORA_ONLINE=1`); real downloads on a PC; same files land in the same folders |
| 5 | **Files dialogs** | R-06: Files' confirm dialogs use the shared alert where the shape is the same | medium (look must match) | screenshots of every Files dialog before/after |
| 6 | **Boot services** | P-01 drop syslogd/klogd, P-02 drop `S40network` if installed (keep `lo` up), P-03 drop the `ntpd` daemon (ora's one-shot stays), P-16 drop `S12input`'s second settle (keep its `modprobe`) | medium | image builds; HW: pad works at the splash, clock set after Wi-Fi, logs written |
| 7 | **Diagnostics behind `ora.debug`** | P-04, P-05, P-06 run only with the boot-log entry; P-08, P-09 (`wpa_cli`, `aplay`) go if nothing else needs them. **Needs your OK:** today these logs are on by default and you've been using them for bring-up | low | boot both entries; logs present only with `ora.debug` |
| 8 | **Kernel: proven dead** | C-01 Xen/virtio/virtualization, C-02 NUMA, C-03 NFS/NFSD, C-05 netfilter/bridge/VLAN/WireGuard/TUN, C-08 extra squashfs codecs, C-09 logo, C-10 `FB_EFI`, C-16 modem PIL; all as `ora.fragment` lines | low on hardware, but it's the kernel | image builds; HW: full boot, suspend/resume, Wi-Fi, BT, sound, USB drive, video out |
| 9 | **Kernel: likely dead** (asks first) | C-04 Btrfs, F2FS, ISO9660 (NTFS3 and ext4 stay for USB drives), C-06 hibernation/swap, C-07 debug options | low–medium | as 8 |
| 10 | **Other devices' patches** (asks first) | K-01…K-09 removed; K-08 only if the RP5 dtb is byte-identical without it | medium | patches apply cleanly; dtb diff empty; HW: both panels, touch, LEDs, speakers, charging |
| 11 | **Firmware** (asks first) | W-01…W-04 one at a time | medium–high | HW per item: battery %, charging, USB-C, sound, suspend, Wi-Fi |
| 12 | **Package trims** (asks first) | P-12 tz zone list; P-10 util-linux to the binaries used; P-11 ffmpeg to h264/hevc/aac/mp4/png (decide which codecs) | medium | clips, stills, first-boot partitioning |
| 13 | **Dev scaffolding gate** (optional) | R-12: `dev` cargo feature (on by default on Windows, off for `--device` builds) for the fake library, scripted shots, debug keys | low | Windows dev run unchanged; device binary smaller |

### UI batches (after the proposal is approved)

| # | Batch | Items | Verify |
|---|---|---|---|
| U1 | **Wiring fixes** | B-01 Quick-menu controls through `settings_changed` (fixes A-04); B-04 confirm on Forget network/device; B-05 focus memory (Settings per tab, back from Files, Library per shelf) | scripted walk; brightness changes live from the Quick menu |
| U2 | **Settings regroup** | the new tab set (Display & Sound, Wi-Fi, Bluetooth, Power, Controls, Games, System), Videos sheet, Date and time sheet, About sheet; renames (Dim screen after, Sleep after, Refresh library, Forget network/device, ScreenScraper login/developer key) | every U-id in the mapping reachable at its new path, checked by script |
| U3 | **Remembered and re-homed** | B-02 screen mode saved; B-06 Reduce transparency row; B-03 Saves (placement per your answer) | conf round trip; screenshots |
| U4 | **Quick menu Performance** (if approved, after a v4 design pass) | Performance tile | screenshots; profile applied |
| U5 | **Continue box art** (your request, 2026-12-06) | B-09: box art on every Continue card; the focused card's newest save screenshot fades in after 1 s | timed screenshots at 0.3, 0.9, 2 s; move and rest again |

UI batches don't change `ora.conf` keys except adding `screen_mode` and `reduce_transparency`,
so a card keeps its settings across the change and back.

## 4. Consolidation opportunities not scheduled

Recorded so they aren't lost; each would be its own proposal.

- One "fetch from the internet" worker for updates, box art and clips (all shell out to
  `curl`); a Rust HTTP client would drop the curl dependency but add a TLS stack to ora.
- Bluetooth through BlueZ's D-Bus API instead of spawning `bluetoothctl` every few seconds
  (fewer processes at idle, faster state, but a D-Bus client crate).
- Start `bluealsa` only when headphones connect (P-13).
- Hardware video decode for clips through Venus (C-12, W-04) instead of software ffmpeg.

## 5. Order and stop points

Batch 0 → 1 → 2 → 3 → U1 → U5 → 4 → 5 → U2 → U3 → 6 → 7* → 8 → 9* → 10* → 11* → 12* → 13* → U4*.
`*` = asks you first. I stop after any batch whose build fails or whose hardware checks you
report failing, and revert it before going on.
