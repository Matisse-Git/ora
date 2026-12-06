#!/bin/bash
# Fails the build when the system's ffmpeg can't do what ora asks of it (src/video.rs): a
# looping clip on Home, a clip played whole, its sound, and a still picture. The Arm ffmpeg
# runs under qemu against the target's own libraries, with ora's exact arguments, on a test
# clip (H.264 + AAC in MP4) and a PNG made by the runner's ffmpeg.
#
#   check-ffmpeg.sh <target dir>
set -euo pipefail

ROOT=$1
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

ffmpeg -loglevel error -f lavfi -i testsrc2=size=320x240:rate=30 -f lavfi -i sine=frequency=440 \
	-t 2 -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest "$W/clip.mp4"
ffmpeg -loglevel error -f lavfi -i testsrc2=size=320x240 -frames:v 1 "$W/pic.png"

arm() { qemu-aarch64-static -L "$ROOT" "$ROOT/usr/bin/ffmpeg" -nostdin -loglevel error "$@"; }
bytes() { # bytes <name> <minimum> <command…>: runs it, checks how much it wrote
	local name=$1 min=$2
	shift 2
	local n
	n=$("$@" | wc -c)
	if [ "$n" -lt "$min" ]; then
		echo "ffmpeg: $name wrote $n bytes, expected at least $min" >&2
		exit 1
	fi
	echo "ok   $name ($n bytes)"
}

W2=480 H2=270
frame=$((W2 * H2 * 4))
# Home's looping clip (How::Loop, without -re so it doesn't take real time).
bytes "looping clip" $((frame * 10)) arm -threads 2 -stream_loop 1 -i "$W/clip.mp4" -an \
	-vf "scale=$W2:$H2:force_original_aspect_ratio=increase,crop=$W2:$H2,fps=30" \
	-frames:v 10 -pix_fmt rgba -f rawvideo -
# A clip played whole in Files (How::Once).
bytes "whole clip" $((frame * 10)) arm -threads 2 -i "$W/clip.mp4" -an \
	-vf "scale=$W2:$H2:force_original_aspect_ratio=decrease,format=rgba,pad=$W2:$H2:(ow-iw)/2:(oh-ih)/2:color=0x00000000,fps=30" \
	-frames:v 10 -pix_fmt rgba -f rawvideo -
# The clip's sound.
bytes "clip sound" 48000 arm -i "$W/clip.mp4" -vn -ac 2 -ar 48000 -f s16le -
# A picture (How::Still).
bytes "still picture" "$frame" arm -threads 2 -i "$W/pic.png" -an \
	-vf "scale=$W2:$H2:force_original_aspect_ratio=decrease,format=rgba,pad=$W2:$H2:(ow-iw)/2:(oh-ih)/2:color=0x00000000" \
	-frames:v 1 -pix_fmt rgba -f rawvideo -
