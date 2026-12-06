#!/bin/bash
# Shrinks Buildroot's output before it is cached. Buildroot decides what is done from the
# .stamp_* files in each package's build folder, and installed results live in host/,
# staging/ and target/, so the sources and objects in build/ can go. A package that changes
# later is cleaned and built from scratch anyway (br-clean-changed.sh).
#
#   br-trim-for-cache.sh <output dir>
set -euo pipefail
OUT=$1

git rev-parse HEAD > "$OUT/.ora-commit"

for d in "$OUT"/build/*/; do
	case "$(basename "$d")" in
	# post-build.sh and the kernel's firmware hook copy from here.
	linux-firmware-*)
		find "$d" -mindepth 1 -maxdepth 1 ! -name '.*' \
			! -name qcom ! -name ath11k ! -name qca -exec rm -rf {} + ;;
	# Finishing the target asks the kernel tree for its version (to index the modules), so
	# it stays, without its objects.
	linux-[0-9]*)
		find "$d" -type f \( -name '*.o' -o -name '*.ko' -o -name '*.a' -o -name '.*.cmd' \) \
			-delete ;;
	*)
		find "$d" -mindepth 1 -maxdepth 1 ! -name '.*' -exec rm -rf {} + ;;
	esac
done

# Made again by every build.
rm -rf "$OUT/images/sdcard.img" "$OUT/images/ora-rp5.img.xz" "$OUT/images/rootfs.squashfs" \
	"$OUT/images/boot.vfat" "$OUT/images/boot-files" "$OUT/images/genimage.tmp" "$OUT/build.log"

du -sh "$OUT"
