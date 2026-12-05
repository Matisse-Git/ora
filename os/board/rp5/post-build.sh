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

# Nothing logs in, and nothing should start a console on the screen.
rm -f "$TARGET_DIR/etc/init.d/S50getty"
