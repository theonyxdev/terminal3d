#!/usr/bin/env bash
# Checks the Linux build in a real pseudo-terminal: it draws, colours come out, and Ctrl+C gives the cursor back.
#   wsl -d Ubuntu -- bash tools/terminal3d/test_linux.sh [path/to/terminal3d]
set -u
cd "$(dirname "$0")"
BIN="${1:-./target/x86_64-unknown-linux-musl/release/terminal3d}"
echo "binary: $BIN"; file "$BIN" 2>/dev/null || true
for mode in "" --color; do
  LOG=$(mktemp)
  script -qec "timeout -s INT 1.5 $BIN $mode; echo RC=\$?" "$LOG" >/dev/null
  echo "mode ${mode:-chars}: $(wc -c < "$LOG") bytes," \
       "half blocks $(grep -ao $'\xe2\x96\x80' "$LOG" | wc -l)," \
       "colour codes $(grep -ao $'\x1b\\[38;2;' "$LOG" | wc -l)," \
       "frames $(grep -ao $'\x1b\\[H' "$LOG" | wc -l)," \
       "cursor restored $(tail -c 400 "$LOG" | grep -ac $'\x1b\\[?25h')," \
       "$(grep -ao 'RC=[0-9]*' "$LOG")"
  rm -f "$LOG"
done
