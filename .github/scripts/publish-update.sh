#!/bin/bash
# Publishes a build as a GitHub release, which handhelds update from (src/update.rs) and
# which anyone can download the card image from.
#
#   publish-update.sh <system.squashfs> <Image> <dtbs.tar> <ora-rp5.img.xz> <build> <commit>
#
# The release is "build-<n>", made a draft first and published once every file is there,
# so a handheld never sees an update.txt whose files aren't up yet. update.txt lists each
# file with its size and SHA-256. Only the newest five builds are kept.
set -euo pipefail

SYSTEM=$1 KERNEL=$2 DTBS=$3 CARD=$4 BUILD=$5 COMMIT=$6
TAG="build-$BUILD"
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

cp "$SYSTEM" "$W/system.squashfs"
cp "$KERNEL" "$W/Image"
cp "$DTBS" "$W/dtbs.tar"
line() { echo "$1 $(stat -c %s "$W/$2") $(sha256sum "$W/$2" | cut -d' ' -f1)"; }
{
	echo "build $BUILD"
	echo "commit $COMMIT"
	line system system.squashfs
	line kernel Image
	line dtbs dtbs.tar
} > "$W/update.txt"
cat "$W/update.txt"

if gh release view "$TAG" >/dev/null 2>&1; then
	echo "Release $TAG is already there: replacing its files."
	gh release upload "$TAG" "$W/system.squashfs" "$W/Image" "$W/dtbs.tar" "$CARD" --clobber
	gh release upload "$TAG" "$W/update.txt" --clobber
	gh release edit "$TAG" --draft=false --latest
else
	gh release create "$TAG" --draft --target "$GITHUB_SHA" --title "ora build $BUILD" \
		--notes "ora build $BUILD ($COMMIT). Write ora-rp5.img.xz to a microSD card with Raspberry Pi Imager, balenaEtcher or Rufus, or update from Settings › System on the handheld."
	gh release upload "$TAG" "$W/system.squashfs" "$W/Image" "$W/dtbs.tar" "$CARD"
	gh release upload "$TAG" "$W/update.txt"
	gh release edit "$TAG" --draft=false --latest
fi
echo "Published $TAG." >> "${GITHUB_STEP_SUMMARY:-/dev/null}"

# The newest five stay.
gh release list --limit 100 --json tagName,createdAt,isDraft \
	-q '[.[] | select(.isDraft | not)] | sort_by(.createdAt) | reverse | .[5:] | .[].tagName' |
	while read -r old; do
		echo "Removing $old"
		gh release delete "$old" --yes --cleanup-tag || true
	done
