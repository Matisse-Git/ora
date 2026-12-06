#!/bin/bash
# After restoring Buildroot's output from the cache: throws away the build of whatever
# changed since the commit that output was built from, so only that is built again.
#
#   br-clean-changed.sh <output dir> <Buildroot dir>
#
# Buildroot doesn't notice a changed package recipe or kernel patch by itself. What is
# rebuilt every time anyway (the root file system, the overlay, post-build and post-image)
# needs nothing here. A changed defconfig never gets this far: it is part of the cache key.
set -euo pipefail
OUT=$1
BR=$2

fresh() {
	echo "$1: starting from scratch"
	rm -rf "$OUT"
	exit 0
}

[ -f "$OUT/.ora-commit" ] || fresh "the cached output doesn't say which commit it is"
OLD=$(cat "$OUT/.ora-commit")
CHANGED=$(git diff --name-only "$OLD" HEAD -- os) || fresh "commit $OLD isn't in the history"
echo "Cached output is from $OLD."

# Buildroot and this repository are checked out afresh each run, so their files are newer
# than the cached stamps, and Buildroot would redo steps (a package's configuration, say)
# whose sources were trimmed away. Everything that really changed is cleaned below.
find "$BR" os -exec touch -h -d 2000-01-01 {} +

clean=()
# An output cached before the kernel tree was kept (br-trim-for-cache.sh) can't finish.
for d in "$OUT"/build/linux-[0-9]*/; do
	[ -f "$d/Makefile" ] || clean+=(linux)
done
for f in $CHANGED; do
	case "$f" in
	os/package/*/*) clean+=("$(cut -d/ -f3 <<<"$f")") ;;
	os/board/rp5/linux/* | os/board/rp5/dts/*) clean+=(linux) ;;
	os/board/rp5/busybox.fragment) clean+=(busybox) ;;
	# The kernel's firmware hook and the cores' make line live here.
	os/external.mk) clean+=(linux $(ls os/package | grep '^libretro-')) ;;
	esac
done

# ora is copied from the checkout, so it is always built again (its crates stay in the
# download cache).
make -C "$OUT" ora-dirclean >/dev/null 2>&1 || true
for p in $(printf '%s\n' "${clean[@]}" | sort -u); do
	[ "$p" = ora ] && continue
	echo "Rebuilding $p"
	# A package that isn't in the configuration (new or removed) has nothing to clean.
	make -C "$OUT" "$p-dirclean" || echo "($p isn't built)"
done
