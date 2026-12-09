#!/usr/bin/env bash
# The output check, on Windows (Git Bash) and Linux alike: the binary must print exactly the frames
# of the v0.1.0 build that was checked by eye in a real Windows Terminal and in Linux (TESTING.md).
# The renderer is deterministic, so the same frames mean the same picture, colours and rotation.
#   bash check_frames.sh path/to/terminal3d[.exe]
set -eu
BIN="$1"
DUMP_MD5=8878f06e4bca8a6dc29cb090f11449cd   # --dump 31: 31 character frames
RGB_MD5=81dd78b7c1146c0444c05cca5bc3a094    # --rgb 30: 30 colour frames, raw RGB 80x80
dump=$("$BIN" --dump 31 | md5sum | cut -c1-32)
rgb=$("$BIN" --rgb 30 | md5sum | cut -c1-32)
echo "$BIN: --dump $dump, --rgb $rgb"
[ "$dump" = "$DUMP_MD5" ] || { echo "FAIL: character frames differ from the checked build"; exit 1; }
[ "$rgb" = "$RGB_MD5" ] || { echo "FAIL: colour frames differ from the checked build"; exit 1; }
echo "OK: frames match the checked build"
