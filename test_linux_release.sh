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
bash "$HERE/check_frames.sh" ./terminal3d
bash "$HERE/test_linux.sh" "$PWD/terminal3d"
rm -rf "$T"
