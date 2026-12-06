# Hardware test checklist

What only the RP5 can confirm. Nothing here is marked passed by me: tick a box when you've
seen it on the handheld, and note the build (`Settings › System › About`) next to it.
Logs referred to are in the `logs` folder on the card's ORA drive.

## Before the refactor (build-30 and earlier)

Features built but, per the old README, never confirmed on the RP5.

- [ ] Sleep: a short press on power fades to black and suspends; any press wakes it, and a
      running game is in its Quick menu with nothing lost
- [ ] Software update: Settings finds a newer build, installs, restart boots the new system;
      OpenABL lists "ora (before the update)" and it still boots
- [ ] Bluetooth: a controller pairs, connects and navigates; it reconnects after a reboot
- [ ] Bluetooth headphones: game sound moves to them and back to the speakers
- [ ] Touch: tap focuses, tap again activates, drag moves the focus, swipe from the left
      edge goes back; touches land where the finger is
- [ ] Rumble: a game that rumbles shakes the RP5; Vibration off stops it
- [ ] Performance profiles: Battery saver caps the CPU, Max raises it (check `ora.txt` for
      "can't write" lines)
- [ ] Fan profiles: Cool spins up sooner than Quiet under the same load
- [ ] Gameplay clips play on Home
- [ ] Speakers and headphone jack both play (`sound.txt` has no "couldn't set" lines)
- [ ] USB-C video out: does anything appear on an external display? (ora has no code for it;
      this records what the kernel does alone)

## Batch 0 — measurements

- [ ] `ora.txt` has a line `ora: home ready at <s> s, rss …, cpu …` after boot. Note the
      seconds: ______
- [ ] `ora.txt` gets a `ora: running at …` line every 10 minutes. Note rss and cpu after
      30 min idle on Home: ______
- [ ] `idle.txt` exists a minute after boot, with `free`, `loadavg` and a process list
- [ ] Everything else behaves as before

## U1 — wiring fixes

- [ ] In a game, Home › Brightness changes the screen brightness as you press Left/Right,
      and it is the same after a restart
- [ ] Home › Volume in a game is the same after a restart
- [ ] Forgetting a saved network asks first; after Forget it no longer joins on its own
- [ ] Forgetting a paired Bluetooth device asks first; after Forget it has to pair again

## U5 — Continue box art

- [ ] Continue cards show box art for games that have it
- [ ] Resting on a card for about a second fades it to the screen from your last save, and
      moving away fades it back; scrolling quickly through the row shows only box art
- [ ] Coming back to Home from a game starts from box art again

## Batch 4 — fetchers

- [ ] Settings › Games › Box art › Get (Storage › Box art before U2) fills in missing box art and the count goes up
- [ ] With a ScreenScraper account filled in, Videos › Get downloads clips and they play on
      Home (never tried before the refactor either)

## U2 — Settings regroup

- [ ] Settings opens on Display & Sound; L1/R1 walk the seven tabs; each keeps its row
- [ ] Brightness and Volume in Display & Sound change the screen and sound at once
- [ ] Power › Performance and Fan behave as before (fan audible on Max/Cool)
- [ ] Games › Files row shows the card's free space and opens Files; B comes back to the row
- [ ] Games › Videos opens the sheet; login and developer key open the keyboard
- [ ] System › Date and time › Time zone changes the clock and, after a reboot, the Wi-Fi
      country still matches (5 GHz networks still listed)
- [ ] System › About shows the build, commit and kernel

## U3 — Remembered choices and Detail › Saves

- [ ] Quick menu › Screen set to Pixel perfect: the next game, and the first game after a
      reboot, start in Pixel perfect
- [ ] Display & Sound › Reduce transparency on: Home, Library and the Quick menu have no blur;
      still on after a reboot
- [ ] Detail › Saves on a game with a slot save: the tiles show the save screenshots; A starts
      the game at that save (check with a real game, e.g. a SNES save mid-level)
- [ ] Detail › Saves › B returns to the Saves button; games without saves show no Saves button

## U4 — Performance in the Quick menu

- [ ] In a game, Quick menu › Performance cycles Battery saver / Balanced / Max; on Max the
      fan follows its setting and a demanding game (PS1 or N64 later) runs smoothly
- [ ] The choice shows the same in Settings › Power › Performance and survives a reboot
- [ ] The Quick menu fits the screen: the grid ends level with the game picture

## Batch 6 — boot services

- [ ] The built-in pad works on the splash and on Home right after boot (no second settle)
- [ ] After joining Wi-Fi the clock is right; `logs/ora.txt` says "the clock is set from the
      internet"
- [ ] `logs/ora.txt`, `wifi.txt`, `sound.txt`, `dmesg.txt` are still written
- [ ] Add games over Wi-Fi still opens from a PC browser (networking without ifupdown)
- [ ] `logs/idle.txt`: no `syslogd`, `klogd`, `crond` or `ntpd` in the process list

## Batch 7 — bring-up logs switch

- [ ] Normal boot: `wifi.txt` still has the `--- wpa_cli status` part, `sound.txt` the mixer
      dump, and `dmesg.txt`/`input.txt` appear (the switch is on by default)
- [ ] Boot log entry: the same logs, and the boot messages stay up a few seconds

## Batch 8 — kernel options off

- [ ] Boots to Home with both boot entries; no penguin logo with the boot log entry
- [ ] Sound from speakers and headphones (the DSPs start: remoteproc still has virtio)
- [ ] Wi-Fi joins and Add games works; Bluetooth pad and headphones connect
- [ ] Sleep and wake; USB drive mounts in Files; Software update finds updates

## Batches 9 and 10 — more kernel options, other handhelds' patches

- [ ] Both panels still light up (the Visionox and the CH13726A variant, whichever yours is)
- [ ] Touchscreen, LEDs, rumble, speakers and charging work as before
- [ ] A USB drive in exFAT and one in NTFS or ext4 still mount in Files
- [ ] Sleep and wake (hibernation is gone; suspend to RAM must still work)

## Batch 12 — ffmpeg trim

- [ ] A gameplay clip plays on Home after resting on a game, with the right colours
- [ ] In Files, a video plays whole with sound, and a picture opens in the viewer
