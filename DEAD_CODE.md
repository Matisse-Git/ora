# Dead code, duplication and bloat

Candidates for removal or consolidation, from the code at `e7573eb`. **Nothing here is
removed until approved.** Each item has evidence, a verdict, risk, and estimated savings.

- **Verdict:** *dead* = proven unused by the evidence given · *uncertain* = probably unused,
  but something outside the code (hardware, firmware loading, udev, the bootloader) could need
  it; needs your call or a hardware test · *keep* = looked at and kept, listed so it isn't
  re-litigated.
- **Savings** are estimates unless marked *measured*. Image numbers are uncompressed unless
  said; the card image is xz. Boot ms are rough: they assume ~25 MB/s card reads and come
  from what the code waits on, not a stopwatch.
- Verification for Rust: `cargo check` on Windows is clean (0 warnings), but Linux-only code
  (`#[cfg(target_os = "linux")]`) is not compiled there, so it was checked by reading.

## 1. Kernel patches for other handhelds

ROCKNIX's SM8250 patch set covers several devices. The RP5 devicetrees
(`sm8250-retroidpocket-rp5*.dts`, `-common.dtsi`) use only these compatibles: ch13726a and
vtdr6130 panels, focaltech ft5452 touch (edt-ft5x06), heroic htr3212 LEDs, retroid gamepad,
qcom spmi haptics, WSA881x speakers over SoundWire, WCD9385, QCA6390 Wi-Fi/BT, pwm-fan,
pm8150/pm8150l regulators, simple-battery, gpio-sbu-mux, usb-c-connector.

| # | Patch | Driver / config | Who uses it | Verdict | Risk | Savings |
|---|---|---|---|---|---|---|
| K-01 | `0047_ASoC--codecs--aw88166--AYN-Odin2…` | `SND_SOC_AW88166=y` | AYN Odin 2 | uncertain (likely dead) | later patches may touch the same files; build would tell | ~40 KB Image, 1 patch |
| K-02 | `0057_Chipone-ICNA35XX-panel` | `DRM_PANEL_CHIPONE_ICNA35XX=y` | other device | uncertain (likely dead) | as above | ~20 KB |
| K-03 | `0060_Mangmi-Pocket-Max-SPI-joypad` | `JOYSTICK_MANGMI_POCKET_MAX=m` | Mangmi Pocket Max | uncertain (likely dead) | as above | module ~20 KB |
| K-04 | `0061_leds-aw200xx-vdd-supply` | `LEDS_AW200XX=m` | other device | uncertain (likely dead) | | module ~15 KB |
| K-05 | `0063_Mangmi-Pocket-Max-HL7139-charge-pump` | `CHARGER_HL7139=y` | Mangmi Pocket Max | uncertain (likely dead) | | ~20 KB |
| K-06 | `0064_Mangmi-Air-Y-Pro-panel` | `DRM_PANEL_MANGMI_AIR_Y_PRO=y` | Mangmi Air | uncertain (likely dead) | | ~15 KB |
| K-07 | `0065-input-touchscreen-add-hynitron-cst66xx` | `TOUCHSCREEN_HYNITRON_CST66XX=y` | other device | uncertain (likely dead) | | ~20 KB |
| K-08 | `0066-regulator-add-qcom-pm8150l-lcdb`, `0067-…-pm8150l-add-lcdb-node` | `REGULATOR_QCOM_LCDB=y` | not referenced by RP5 dts | uncertain | 0067 edits `pm8150l.dtsi`, which the RP5 includes; dropping it changes the RP5's dtb | ~10 KB |
| K-09 | `0104-drm-panel-Add-Retroid-Pocket-6-panel` | adds `DRM_PANEL_VISIONOX_VTDR6130_COG` | **RP5** (its Visionox panel), despite the name | **keep** (found in Batch 10) | — | — |
| K-10 | `0062_wsa881x-shared-powerdown-gpio` | WSA881x | RP5 speakers likely | **keep** until proven otherwise | speakers | — |
| K-11 | `0010-leds-htr3212`, `0015-…edt-ft5x06…`, `0008-retroid-gamepad`, `0009-qcom-spmi-haptics`, panels `0058`/`0105` | used by RP5 dts | RP5 | keep | — | — |

Together K-01…K-09: 10 patch files (~2.5k lines of the 14k), ~0.2 MB Image. The win is
maintenance (fewer patches to refresh on every kernel bump), not size. **Proof needed:** a
CI build with them removed, then the hardware checklist (display on both panels, touch,
LEDs, speakers, charging).

## 2. Kernel configuration

`linux.config` is ROCKNIX's generic SM8250 config (8,441 lines, 1,942 `=y`, 264 `=m`). The
kernel `Image` is **28.3 MB** (*measured*, release build-30). ora needs: squashfs-zstd root,
vfat + exfat, the RP5 hardware, USB host + mass storage, Bluetooth HID, ALSA, DRM/MSM,
cpufreq/devfreq/thermal, suspend.

| # | Option(s) | Evidence it's unused | Verdict | Risk | Savings |
|---|---|---|---|---|---|
| C-01 | `XEN`, `VIRTUALIZATION`, `VIRTIO*` (balloon, blk, net, console, pci, mmio) | bare-metal handheld | dead | none on hardware | ~0.5–1 MB Image |
| C-02 | `NUMA` | single-socket SoC | dead | none | small, some boot ms |
| C-03 | `NFS_FS`, `NFS_V3`, `NFSD` (built in) | no network filesystems used | dead | none | ~0.5–0.8 MB |
| C-04 | `BTRFS_FS`, `F2FS_FS`, `ISO9660_FS` (built in), `NTFS3_FS=m` | card uses vfat/squashfs/exfat; a USB drive could be NTFS or ext4 | uncertain: **NTFS3 and EXT4 are a USB-drive feature** (F-122); Btrfs/F2FS/ISO9660 very likely dead | a user's USB drive format | ~1.5 MB for Btrfs+F2FS |
| C-05 | `NETFILTER`, `IP_NF_IPTABLES`, `NF_TABLES=m`, `BRIDGE=m`, `VLAN_8021Q=m`, `WIREGUARD=m`, `TUN=m` | no firewall, bridge or VPN code | dead | none | ~0.3 MB Image + modules |
| C-06 | `HIBERNATION`, `SWAP`, `ZRAM=m` | no swap partition; suspend-to-RAM only | uncertain for `ZRAM` (could help a future N64/PSP core); dead for hibernation | none | small |
| C-07 | `DEBUG_FS`, `SLUB_DEBUG`, `AUDIT`, `BPF_SYSCALL`, `PROFILING`, `PERF_EVENTS`, `IKCONFIG`, `MAGIC_SYSRQ` | nothing reads them | uncertain: debugfs is handy for DPU/thermal bring-up | debugging on hardware | ~0.3–0.5 MB, slight RAM |
| C-08 | `SQUASHFS_XZ`, `_LZO`, `_ZLIB`, `_XATTR` | the root is zstd (`BR2_TARGET_ROOTFS_SQUASHFS4_ZSTD`, `patch-image.sh -comp zstd`) | dead | none | ~50 KB |
| C-09 | `LOGO`, `LOGO_LINUX_CLUT224` | ora has its own splash; Tux would show before it if fbcon draws | dead (behaviour change: possibly removes a Tux flash) | none | ~10 KB, removes a visual |
| C-10 | `FB_EFI` with `video=efifb:off` on the cmdline | the cmdline turns it off | dead | none | ~20 KB |
| C-11 | `VT`, `VT_CONSOLE`, `FRAMEBUFFER_CONSOLE` | `console=tty3` and the boot-log entry use them | **keep** (F-04 boot log on screen) | — | — |
| C-12 | `MEDIA_SUPPORT`, `VIDEO_DEV`, `VIDEO_QCOM_VENUS=m` (+ VPU firmware) | ffmpeg decodes clips in software; Venus could hardware-decode them | uncertain: unused today, valuable later | none today | ~1 MB modules + 2.5 MB firmware |
| C-13 | `SND_USB_AUDIO=y` | USB-C headphones/DACs | **keep** (works today without code) | — | — |
| C-14 | `HID_*` third-party (Nintendo, Sony, Microsoft, Logitech…), `JOYSTICK_XPAD` | Bluetooth/USB controllers (F-71) | keep | — | — |
| C-15 | `CGROUPS`, `NAMESPACES`, `USER_NS`, `SECURITY*` | BusyBox init uses none | uncertain (some userspace tools probe them) | low | small |
| C-16 | `QCOM_Q6V5_MSS=m` (modem) | the RP5 has no modem | dead | none | module ~50 KB |

Realistic total for C-01…C-10, C-16: **~3–5 MB off the 28.3 MB Image** (~11–18%), roughly
100–200 ms less for OpenABL to read it, and fewer initcalls at boot. Everything goes in one
`ora.fragment` diff so it stays reviewable against ROCKNIX's base.

## 3. Firmware in the rootfs (`post-build.sh`)

| # | Firmware | Used by | Verdict | Savings |
|---|---|---|---|---|
| W-01 | `qcom/a650_*` (also built into the kernel) | GPU; the rootfs copies are only for after boot | uncertain: the kernel already has them (`CONFIG_EXTRA_FIRMWARE`), so the rootfs copy is likely redundant | ~0.1 MB |
| W-02 | `qcom/sm8250/cdsp*` | compute DSP; nothing in ora or the cores uses it | uncertain (remoteproc may expect it; `S30dsp` starts every one) | ~6 MB est. |
| W-03 | `qcom/sm8250/Thundercomm/RB5/slpi*` | sensor DSP; ora reads no sensors | uncertain (battery/charger or USB-C on some SM8250 boards go through it) | ~5 MB est. |
| W-04 | `qcom/vpu/vpu20_p4.mbn` | Venus video decode (C-12) | uncertain | ~2.5 MB est. |
| W-05 | `ath11k/QCA6390/hw2.0/*.bin`, `qca/htbtfw20.tlv`, `qca/htnv20.bin`, `adsp*` | Wi-Fi, Bluetooth, audio | keep | — |

W-02…W-04 are the biggest single size wins in the system image (perhaps 10+ MB of the
55 MB squashfs, before compression) but each needs a hardware test: battery %, charging,
USB-C, sound, suspend.

## 4. Packages and services

The defconfig has 53 `BR2_PACKAGE_` lines. The system squashfs is **55.5 MB** (*measured*).

| # | Item | Evidence | Verdict | Risk | Savings |
|---|---|---|---|---|---|
| P-01 | `S01syslogd`, `S02klogd` (BusyBox defaults) | nothing reads `/var/log/messages`; logs go to `/ora/logs` | uncertain whether installed (Buildroot default is yes); dead if so | none | 2 processes, ~0.5 MB RAM, ~20 ms boot |
| P-02 | `S40network` (ifupdown-scripts, Buildroot default with BusyBox init) | `BR2_SYSTEM_DHCP=""`; Wi-Fi is brought up by `S41wifi` | uncertain whether installed; dead if so (only `lo`) | `lo` must still come up | ~20 ms |
| P-03 | `ntpd -p pool.ntp.org` daemon in `S41wifi` | ora runs `ntpd -n -q` itself on going online (`platform::sync_time`) | duplicate | the daemon also disciplines drift over long sessions | 1 process, periodic network wakeups |
| P-04 | `S41wifi` diagnostics (25 s of `iw`, `wpa_cli`, `dmesg` into `wifi.txt`) | bring-up aid | keep behind `ora.debug`, or keep as is (your call) | losing a debug log | ~25 s of background work per boot |
| P-05 | `S40sound` `aplay -l` + `amixer contents` dump | bring-up aid | as P-04 | as P-04 | small |
| P-06 | `ora-session` 20 s `dmesg`/`input.txt` dump | bring-up aid | as P-04 | as P-04 | small |
| P-07 | `ora-session` `sync` every 15 s forever | keeps logs on the card through a forced power-off (F-09) | keep the feature; consider `sync` only after log writes, or 60 s | log loss on hard off | one wakeup per 15 s at idle |
| P-08 | `BR2_PACKAGE_WPA_SUPPLICANT_CLI` (`wpa_cli`) | used only by `S41wifi` diagnostics; ora uses the control socket | dead if P-04 goes | none | ~0.1 MB |
| P-09 | `BR2_PACKAGE_ALSA_UTILS_APLAY` | used only by `S40sound` diagnostics | dead if P-05 goes | none | ~0.1 MB |
| P-10 | `BR2_PACKAGE_UTIL_LINUX_BINARIES` | builds dozens of tools; scripts use `partx`, `blkid`, `findfs` (BusyBox has `blkid`/`findfs`) | uncertain: needs a list of which binaries win over BusyBox's | `S20storage` first boot | ~1–2 MB |
| P-11 | ffmpeg with every codec and the full program | used for MP4 clips (H.264 from ScreenScraper) and PNG stills (`video.rs`) | uncertain: trimming to h264/aac/mp4/png drops user clips in other formats | user videos | **est. 10–20 MB**, the largest package |
| P-12 | Full tzdata (`BR2_TARGET_TZ_INFO`) | ora offers 46 zones (`ZONES`) | dead beyond those 46 (`BR2_TARGET_TZ_ZONELIST`) | adding a city later means a rebuild | ~0.5–1 MB |
| P-13 | `bluealsa` running with no headphones | starts at boot unconditionally | keep (F-117 needs it when headphones connect); could start on demand | BT audio | ~2 MB RAM |
| P-14 | `bt.rs` polling `bluetoothctl` every few seconds even with no devices | needed to notice headphones (`State::audio`) | keep; consider polling only when something is paired | headphones not noticed | process spawns at idle |
| P-15 | `iw` | `S41wifi` uses `iw reg reload` functionally | keep | — | — |
| P-17 | BusyBox `crond` (`S50crond`), found in Batch 0's file list | no crontab anywhere in the overlay or the code; nothing schedules anything | dead | none | 1 process; **removed in Batch 6** |
| P-16 | `S12input` `udevadm settle --timeout=5` | `S10udev` already triggers and settles; `S12input` adds `modprobe retroid` then settles again | uncertain: the second settle covers the module just loaded | pad not found by SDL at start (SDL hot-plugs anyway) | 0–5 s boot |

## 5. Rust: duplicates, stale bits, noise

| # | What | Evidence | Verdict | Savings |
|---|---|---|---|---|
| R-01 | `ZONES` (46 city/zone pairs) and `COUNTRIES` (45 zone/country pairs) are parallel tables | `ui/settings.rs:50`, `:101` | consolidate into one `(city, zone, country)` table | ~50 LOC |
| R-02 | `build_wifi` / `build_bt` and `settings_wifi` / `settings_bt` are near copies | `ui/settings.rs:347`, `:422`, `:828`, `:841` | consolidate the "rebuild a dynamic list, keep focus by label" part | ~60 LOC |
| R-03 | `ui/covers.rs` and `ui/clips.rs` repeat start/poll/toast/task-card logic; `boxart.rs` and `clips.rs` repeat curl download, `.missing` lists and progress | both pairs side by side | consolidate into one "fetcher" shape with two sources | ~150–200 LOC estimated; **done in Batch 4: about 0 net** (see REFACTOR_REPORT) |
| R-04 | Quick-menu Volume/Brightness bypass `settings_changed` (the A-04 bug) | `ui/play.rs:740` | route through `settings_changed` (fixes the bug, removes the special case) | ~10 LOC |
| R-05 | Console data in three places: `model.rs consoles()`, `play.rs core_name` + `core_title`, `boxart.rs repos`, `clips.rs system_id`, `S20storage`'s folder list | `grep '"snes"'` | one console table in `model.rs` | ~60 LOC, one place to add a console |
| R-06 | Files has its own dialogs, buttons and action panel next to the shared `Overlay::Alert` / `Sheet` | `ui/files.rs` `Dialog`, `Panel`, `files_button` vs `ui/overlay.rs` | consolidate where the shapes match (confirm dialogs) | ~150 LOC; UI must look the same. **Dropped in Batch 5:** no Files dialog has the alert's shape (thumbnail, extras switch, side-by-side buttons) |
| R-07 | Stale `#[allow(dead_code)]` on `TITLE_S` and `draw_right`, which are used | `src/text.rs:32`, `:216`; used in `ui/files.rs`, `ui/cards.rs`, `ui/addgames.rs` | dead attribute | 2 lines |
| R-08 | Stale doc comment: `settings_bt` says it keeps the Wi-Fi tab and scans every 5 s | `ui/settings.rs:826` | fix | — |
| R-09 | Orphan doc line "Starts the core for the launched game." above `open_sound` | `ui/play.rs:419` | delete | 1 line |
| R-10 | `bt.rs` header says `S40bluetoothd` restores pairings; it's `S39bluetooth` | `bt.rs:8` | fix | — |
| R-11 | `restart()` (back to splash) exists only for non-Linux Restart | `ui/overlay.rs:390` | keep (F-25 dev build) | — |
| R-12 | Dev scaffolding in the device binary: fake library (~110 LOC of game data), `--press/--shot` driver (~120 LOC), `WINDOWS_ZONES`, F3/F4 | `model.rs:383`, `main.rs`, `platform.rs` | **keep** (F-25…F-27 are your tools); option: compile out of `--device` builds with a `dev` cargo feature | ~40 KB binary if gated |
| R-13 | `eprintln!` at 64 call sites | `grep eprintln` | keep (they are `ora.txt`) | — |

No commented-out code blocks were found (`grep` for commented `let/fn/if/self./match`).

## 6. Docs and repo

| # | What | Verdict | Savings |
|---|---|---|---|
| D-01 | README "What works" (≈110 lines) re-describes every screen and overlaps `os/README.md` and now `FEATURE_INVENTORY.md` | trim to a summary + links | ~100 lines |
| D-02 | README "Not yet" says sleep, updates, Bluetooth etc. are untried on the RP5; will go stale as `HARDWARE_TEST_CHECKLIST.md` is worked through | move status into the checklist | — |
| D-03 | `post-image.sh` writes `README.txt` to the boot partition | keep (tells PC users not to touch it) | — |
| D-04 | `80-net-name-slot.rules`, `80-net-setup-link.rules` only keep the name `wlan0` "for the logs and docs" | keep (cheap, makes logs predictable) | — |

## 7. Totals (estimates)

| Area | Estimate if every *dead* item goes | If *uncertain* items are proven and go too |
|---|---|---|
| Kernel Image (28.3 MB) | −3 to −5 MB | −4 to −7 MB |
| System squashfs (55.5 MB) | −1 to −2 MB | −15 to −30 MB (ffmpeg trim, DSP/VPU firmware) |
| Rust LOC (19,363) | −~20 | −~550 (consolidation R-01…R-06) |
| Kernel patches (61 files) | 0 | −10 |
| Boot to Home | −~50 ms | −0.2 to −5 s (P-16 settle, Image size) |
| Idle processes | −2 or 3 (syslogd, klogd, ntpd) | −1 more (bluealsa on demand) |
| Idle wakeups | — | fewer `bluetoothctl` spawns and `sync`s |
