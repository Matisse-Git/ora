#!/bin/bash
# Fails the build when a libretro core needs a symbol nothing in the system defines, which
# ora would report as "Can't open: undefined symbol: …" (dlopen with RTLD_NOW).
#
#   check-cores.sh <target dir>
#
# readelf reads Arm binaries on any runner: every symbol a core leaves undefined (weak
# ones may stay so) must be defined by the core itself or by a library under /lib or /usr/lib.
set -euo pipefail

ROOT=$1
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

syms() { # syms <file> <defined|undefined>: global dynamic symbols, without @VERSION
	# Not every *.so* is ELF (linker scripts, gdb helpers): those just define nothing.
	{ readelf --dyn-syms -W "$1" 2>/dev/null || true; } | awk -v want="$2" '
		$1 ~ /:$/ && NF >= 8 {
			i = 7; while ($i ~ /^\[/) i++   # Arm marks some symbols [VARIANT_PCS]
			ndx = $i; name = $(i + 1); sub(/@.*/, "", name)
			if (name == "") next
			if (want == "undefined" && ndx == "UND" && $5 == "GLOBAL") print name
			if (want == "defined" && ndx != "UND") print name
		}'
}

find "$ROOT/lib" "$ROOT/usr/lib" -maxdepth 1 -name '*.so*' -type f |
	while read -r lib; do syms "$lib" defined; done | sort -u > "$W/system"

bad=0
for core in "$ROOT"/usr/lib/libretro/*.so; do
	syms "$core" undefined | sort -u > "$W/needs"
	missing=$(comm -23 "$W/needs" "$W/system")
	if [ -n "$missing" ]; then
		echo "$(basename "$core") won't open; nothing defines: $(echo $missing)" >&2
		bad=1
	else
		echo "ok   $(basename "$core")"
	fi
done
exit $bad
