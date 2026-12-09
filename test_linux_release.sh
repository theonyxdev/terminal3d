#!/usr/bin/env bash
# Unpacks the Linux release archive in a clean folder and runs every check on the shipped binary.
#   bash test_linux_release.sh
set -eu
HERE="$(cd "$(dirname "$0")" && pwd)"
T=$(mktemp -d)
tar xzf "$HERE"/dist/terminal3d-v*-linux-x86_64.tar.gz -C "$T"
cd "$T"/terminal3d-v*-linux-x86_64
ls -l
[ -x terminal3d ] || { echo "FAIL: not executable"; exit 1; }
[ -f models/pyramid.obj ] || { echo "FAIL: example model missing"; exit 1; }
for f in onyx.obj onyx.mtl rostock_laage_airport_1k.hdr LICENSE.md; do [ -f models/$f ] || { echo "FAIL: models/$f missing"; exit 1; }; done
bash "$HERE/check_frames.sh" ./terminal3d
bash "$HERE/test_linux.sh" "$PWD/terminal3d"
rm -rf "$T"
