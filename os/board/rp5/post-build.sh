#!/bin/sh
# Picks the firmware the RP5 needs out of linux-firmware (the same list as
# ROCKNIX's SM8250 kernel-firmware.dat).
set -eu
TARGET_DIR="$1"
SRC=$(ls -d "$BUILD_DIR"/linux-firmware-*/ | head -n 1)
DST="$TARGET_DIR/lib/firmware"

copy() { # copy <file under linux-firmware> [<directory under /lib/firmware>]
	for f in "$SRC"$1; do
		[ -f "$f" ] || { echo "post-build: missing firmware $1" >&2; exit 1; }
		rel=${f#"$SRC"}
		dir=${2:-$(dirname "$rel")}
		mkdir -p "$DST/$dir"
		cp -L "$f" "$DST/$dir/"
	done
}

copy 'qcom/a650_gmu.bin'
copy 'qcom/a650_sqe.fw'
copy 'qcom/sm8250/a650_zap.mbn'
copy 'qcom/sm8250/adsp*'
copy 'qcom/sm8250/cdsp*'
copy 'qcom/sm8250/Thundercomm/RB5/slpi*' qcom/sm8250
copy 'qcom/vpu/vpu20_p4.mbn'
copy 'ath11k/QCA6390/hw2.0/*.bin'
copy 'qca/htbtfw20.tlv'
copy 'qca/htnv20.bin'

# Which build this is, for Settings and software updates: the number of commits on
# main, which both image workflows share (ORA_BUILD and ORA_COMMIT can say otherwise).
REPO=$(cd "$(dirname "$0")/../../.." && pwd)
build=${ORA_BUILD:-$(git -C "$REPO" rev-list --count HEAD 2>/dev/null || echo 0)}
commit=${ORA_COMMIT:-$(git -C "$REPO" rev-parse --short=7 HEAD 2>/dev/null || echo "")}
printf 'build=%s\ncommit=%s\n' "$build" "$commit" > "$TARGET_DIR/etc/ora-release"

# Where S20storage mounts the boot and ORA partitions: the root is a read-only squashfs,
# so nothing can make them at boot.
mkdir -p "$TARGET_DIR/boot" "$TARGET_DIR/ora"

# Bluetooth pairings: BlueZ keeps them in /var/lib/bluetooth, which has to be writable and
# allow ":" in names (the ORA partition is exFAT), so it lives in /tmp. S39bluetooth
# restores it from /ora/system/bluetooth.tar, which ora saves after each change.
rm -rf "$TARGET_DIR/var/lib/bluetooth"
mkdir -p "$TARGET_DIR/var/lib"
ln -sfn /tmp/bluetooth "$TARGET_DIR/var/lib/bluetooth"

# Nothing logs in, and nothing should start a console on the screen.
rm -f "$TARGET_DIR/etc/init.d/S50getty"
