#!/usr/bin/env bash
# Unpacks the Linux release archive in a clean folder and runs the same checks on the shipped binary.
#   wsl -d Ubuntu -- bash tools/terminal3d/test_linux_release.sh
set -eu
HERE="$(cd "$(dirname "$0")" && pwd)"
T=$(mktemp -d)
tar xzf "$HERE"/dist/terminal3d-v*-linux-x86_64.tar.gz -C "$T"
cd "$T"/terminal3d-v*-linux-x86_64
ls -l
echo "same frames as Windows (rgb md5): $(./terminal3d --rgb 30 | md5sum | cut -c1-32)"
bash "$HERE/test_linux.sh" "$PWD/terminal3d"
rm -rf "$T"
