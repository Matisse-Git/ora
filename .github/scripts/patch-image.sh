#!/bin/bash
# Puts a freshly built ora into an existing card image, without rebuilding the system.
#
#   patch-image.sh <ora-rp5.img.xz> <ora binary> <assets folder> <output .img.xz>
#
# ORA_BUILD and ORA_COMMIT, when set, are written to /etc/ora-release; SYSTEM_OUT, when
# set, gets a copy of the new system partition (for publishing it as an update).
#
# It unpacks the system partition (squashfs), swaps /usr/lib/ora, packs it again the
# way Buildroot does (zstd, 128K blocks) and writes it back into the same partition, so the
# partition table, the boot partition and the root PARTUUID stay as they were.
set -euo pipefail

BASE=$1 ORA=$2 ASSETS=$3 OUTPUT=$4
WORK=$(mktemp -d)
trap 'sudo rm -rf "$WORK"' EXIT

xz -dc "$BASE" > "$WORK/card.img"

# The system partition is the second one; sfdisk reports sectors of 512 bytes.
read -r START SIZE < <(sfdisk -J "$WORK/card.img" |
	jq -r '.partitiontable.partitions[1] | "\(.start) \(.size)"')
echo "System partition: sector $START, $((SIZE * 512 / 1048576)) MiB"
dd if="$WORK/card.img" of="$WORK/system.squashfs" bs=512 skip="$START" count="$SIZE" status=none

sudo unsquashfs -q -d "$WORK/root" "$WORK/system.squashfs"
[ -x "$WORK/root/usr/lib/ora/ora" ] || { echo "The base image has no /usr/lib/ora/ora" >&2; exit 1; }

# ora must only need libraries the image has.
missing=0
for lib in $(readelf -d "$ORA" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'); do
	if [ -z "$(sudo find -H "$WORK/root/lib" "$WORK/root/usr/lib" -name "$lib" -print -quit)" ]; then
		echo "The image has no $lib, which this ora needs" >&2
		missing=1
	fi
done
[ "$missing" = 0 ] || exit 1

sudo install -m 0755 "$ORA" "$WORK/root/usr/lib/ora/ora"
sudo rm -rf "$WORK/root/usr/lib/ora/assets"
sudo cp -r "$ASSETS" "$WORK/root/usr/lib/ora/assets"

if [ -n "${ORA_BUILD:-}" ]; then
	printf 'build=%s\ncommit=%s\n' "$ORA_BUILD" "${ORA_COMMIT:-}" | sudo tee "$WORK/root/etc/ora-release" >/dev/null
fi

sudo mksquashfs "$WORK/root" "$WORK/new.squashfs" -noappend -comp zstd -b 128K -quiet
NEW=$(stat -c %s "$WORK/new.squashfs")
if [ "$NEW" -gt $((SIZE * 512)) ]; then
	echo "The new system ($NEW bytes) no longer fits its partition" >&2
	exit 1
fi
dd if="$WORK/new.squashfs" of="$WORK/card.img" bs=512 seek="$START" conv=notrunc status=none
[ -z "${SYSTEM_OUT:-}" ] || cp "$WORK/new.squashfs" "$SYSTEM_OUT"

xz -T0 -6 -c "$WORK/card.img" > "$OUTPUT"
ls -l "$OUTPUT"
