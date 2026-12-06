#!/bin/sh
# Makes the boot partition and assembles the microSD card image.
set -eu
BOARD_DIR=$(dirname "$0")
export PATH="$HOST_DIR/bin:$HOST_DIR/sbin:$PATH"
B="$BINARIES_DIR"
# System A's PARTUUID: the first one in genimage.cfg.
ROOT=$(sed -n 's/.*partition-uuid = "\(.*\)"/\1/p' "$BOARD_DIR/genimage.cfg" | head -n 1)

# The boot partition's files.
F="$B/boot-files"
rm -rf "$F"
mkdir -p "$F/loader/entries" "$F/dtbs/qcom" "$F/logs"
cp "$B/Image" "$F/Image"
cp "$B"/sm8250-retroidpocket-rp5*.dtb "$F/dtbs/qcom/"
cp "$BOARD_DIR/boot/loader/loader.conf" "$F/loader/"
for e in "$BOARD_DIR"/boot/loader/entries/*.conf; do
	sed "s/@ROOT@/$ROOT/" "$e" > "$F/loader/entries/$(basename "$e")"
done
cat > "$F/README.txt" <<TXT
This is ora's boot partition. Leave the files here as they are.
Logs from the last boot are in the logs folder on the ORA drive.
To turn the picture, add ora.rotate=90 (or 0, 180, 270) to the end of the
options line in loader/entries/1-ora.conf.
TXT

rm -f "$B/boot.vfat"
truncate -s 256M "$B/boot.vfat"
mkfs.vfat -F 32 -n ORA-BOOT "$B/boot.vfat" >/dev/null
mcopy -s -i "$B/boot.vfat" "$F"/* ::/

# Zeros for the start of system B.
head -c 4194304 /dev/zero > "$B/blank.img"

# The devicetrees as the update carries them (src/update.rs unpacks this onto /boot).
tar -cf "$B/dtbs.tar" -C "$F" dtbs

rm -rf "$B/genimage.tmp"
genimage \
	--rootpath "$TARGET_DIR" \
	--tmppath "$B/genimage.tmp" \
	--inputpath "$B" \
	--outputpath "$B" \
	--config "$BOARD_DIR/genimage.cfg"

# The download: write it to a card with Raspberry Pi Imager, balenaEtcher or Rufus.
xz -T0 -6 -k -f "$B/sdcard.img"
mv -f "$B/sdcard.img.xz" "$B/ora-rp5.img.xz"
