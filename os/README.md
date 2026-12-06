# ora for the Retroid Pocket 5

This folder is a Buildroot external tree. It builds a microSD card image that boots the RP5
straight into ora. Android stays on the internal storage, untouched.

GitHub Actions makes the image two ways. Each run attaches `ora-rp5` (the file
`ora-rp5.img.xz`):

- **RP5 image** (`.github/workflows/image.yml`) builds the whole system with Buildroot, on
  every push that changes `os/`. It keeps Buildroot's output between runs and rebuilds only
  what changed: a boot script or one emulator takes minutes, the kernel longer. A changed
  defconfig, or *Build everything from scratch* when started by hand, takes about an hour.
- **ora quick image** (`.github/workflows/ora.yml`) builds only ora, on every push that
  changes only ora's code, and puts it into the last full image. It takes a few minutes.

```powershell
gh run download --repo Matisse-Git/ora --name ora-rp5
```

## What's on the card

| Partition | What it holds |
|---|---|
| `ORA-BOOT` (FAT32, 256 MB) | Boot entries, the kernel, the RP5 devicetrees and `logs/` |
| `ora-system` (squashfs, read-only) | Everything else: BusyBox, Mesa, SDL2, ora |
| `ORA` (exFAT, the rest of the card) | `games/`, `saves/`, `bios/`. Made on first boot |

A PC can read `ORA-BOOT` and `ORA`.

## How it boots

1. OpenABL, the bootloader in the RP5's `abl` partition, reads `loader/entries/*.conf` on the
   card's FAT partition (Boot Loader Specification entries).
2. It starts the kernel (Linux 7.2 with ROCKNIX's SM8250 patches) through its EFI stub, with the
   devicetree of the *Device model* picked in OpenABL's menu.
3. The kernel mounts the squashfs root by its fixed PARTUUID. There's no initramfs.
4. BusyBox init mounts things, starts eudev, makes or mounts the ORA partition, and starts the
   DSPs. Then it runs `ora-session` on tty1, which runs `ora --device` and restarts it if it
   stops.

## Putting it on the handheld

You need OpenABL in the RP5's `abl` partition. ROCKNIX's install flashes it, or see
[OpenABL](https://github.com/OpenHandheldCollective/OpenABL). Back up the stock `abl` first.
Flashing a bootloader is the one step that can leave the handheld unable to start, so do it
yourself, following OpenABL's own steps.

1. Write `ora-rp5.img.xz` to a microSD card with Raspberry Pi Imager, balenaEtcher or Rufus.
   This erases the card.
2. Put the card in the RP5 and hold **Volume Down** while turning it on, to open OpenABL's menu.
3. Set **Device model** to *Retroid Pocket 5*. If the screen stays black, try *Retroid Pocket 5
   Visionox*: there are two panels.
4. Set **Boot mode** to *Linux* and **Boot source** to *Auto* or *SD card*, then choose
   **Start**.

The first boot takes a few extra seconds to make the ORA partition.

## Games

Put the card in a PC and open `ORA`. Games go in `games`, one folder per console:

| Folder | Console | Files | Emulator |
|---|---|---|---|
| `nes` | NES | `.nes` `.fds` `.unf` | FCEUmm |
| `snes` | Super Nintendo | `.sfc` `.smc` | Snes9x |
| `gb` | Game Boy and Color | `.gb` `.gbc` | Gambatte |
| `gba` | Game Boy Advance | `.gba` | mGBA |
| `genesis` | Genesis | `.md` `.gen` `.smd` `.bin` | Genesis Plus GX |
| `ps1` | PlayStation | `.cue` `.chd` `.pbp` `.m3u` | PCSX ReARMed |
| `n64` | Nintendo 64 | `.n64` `.z64` `.v64` | not yet |

- PlayStation games run without a BIOS, but run better with one: put `scph5501.bin` (or
  another PlayStation BIOS you own) in `bios`.
- Saves land in `saves/<console>/`: `.srm` is the battery save, `.state1` to `.state8` the
  save slots, and `.resume` where Quit left off. Each state has a `.png` screenshot beside it.

## When something is wrong

- **Logs:** put the card in a PC and open `ORA-BOOT`. In the `logs` folder:
  - `dmesg.txt`: the kernel's log, about 20 s after boot.
  - `ora.txt`: what ora printed.
  - `first-boot.txt`: making the ORA partition.
  - `sound.txt`: the sound card, the mixer settings that failed, and every control.
  - `input.txt`: the input devices, the loaded modules and what udev knows about each.
  - `wifi.txt`: Wi-Fi starting: the driver, wlan0 and wpa_supplicant.
- **The boot log on screen:** in OpenABL's menu, *Boot entries* lists *ora (boot log on
  screen)*, which shows the kernel's messages while it starts.
- **The picture is upside down or sideways:** add `ora.rotate=90` (or `0`, `180`, `270`) to the
  end of the `options` line in `loader/entries/1-ora.conf` on `ORA-BOOT`.

## What ora keeps on the card

`/ora/system` (the `system` folder on the ORA partition) holds what ora remembers, as text:

- `ora.conf`: the settings.
- `library.txt`: favorites and play time.
- `wpa_supplicant.conf`: the Wi-Fi networks joined.
- `clock`: the time at the last turn off, so the clock isn't reset without Wi-Fi.

## Buttons outside the game

- **Power:** press to sleep (the machine suspends; press again to wake), hold for the Power
  menu (Sleep, Restart, Turn off). A game pauses in its Quick menu first.
- **Volume:** changes ora's volume, in games too.

## Not yet

Bluetooth, box art, N64 games (they need OpenGL), and switching between the speakers and
headphones: for now both play.

## Where things are

| Path | What it holds |
|---|---|
| `configs/ora_rp5_defconfig` | The Buildroot configuration |
| `board/rp5/linux/` | ROCKNIX's SM8250 kernel config and patches, and ora's config fragment |
| `board/rp5/dts/` | The RP5 devicetrees, from ROCKNIX |
| `board/rp5/boot/` | The boot entries |
| `board/rp5/rootfs-overlay/` | `inittab`, the init scripts (storage, DSPs, sound), `asound.conf` and `ora-session` |
| `board/rp5/post-build.sh` | Picks the firmware out of linux-firmware |
| `board/rp5/post-image.sh`, `genimage.cfg` | The boot partition and the card image |
| `package/ora/` | Builds ora from this repository |
| `package/libretro-*/` | The emulators, pinned to the commits ROCKNIX builds |

The kernel pieces come from [ROCKNIX](https://github.com/ROCKNIX/distribution) at commit
`c0ab3dc` (GPL-2.0). The `1-`, `2-` and `3-` prefixes on the patches keep ROCKNIX's order:
mainline, then 7.2, then SM8250. They are refreshed to apply exactly to Linux 7.2, because Buildroot
applies patches with no fuzz.
