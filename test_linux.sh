#!/usr/bin/env bash
# Checks the Linux build in a real pseudo-terminal: it draws, colours come out, and Ctrl+C gives the cursor back.
# Exits non-zero on any failure (CI runs it before a release).
#   bash test_linux.sh [path/to/terminal3d]
set -u
cd "$(dirname "$0")"
BIN="${1:-./target/x86_64-unknown-linux-musl/release/terminal3d}"
echo "binary: $BIN"; file "$BIN" 2>/dev/null || true
fail=0
for mode in "" --color; do
  LOG=$(mktemp)
  script -qec "timeout -s INT 1.5 $BIN $mode; echo RC=\$?" "$LOG" >/dev/null
  frames=$(grep -ao $'\x1b\\[H' "$LOG" | wc -l)
  blocks=$(grep -ao $'\xe2\x96\x80' "$LOG" | wc -l)
  colours=$(grep -ao $'\x1b\\[38;2;' "$LOG" | wc -l)
  cursor=$(tail -c 400 "$LOG" | grep -ac $'\x1b\\[?25h')
  rc=$(grep -ao 'RC=[0-9]*' "$LOG" | tail -1)
  echo "mode ${mode:-chars}: frames $frames, half blocks $blocks, colour codes $colours, cursor restored $cursor, $rc"
  [ "$frames" -ge 20 ] || { echo "FAIL: too few frames"; fail=1; }
  [ "$cursor" -ge 1 ] || { echo "FAIL: Ctrl+C did not restore the cursor"; fail=1; }
  [ "$rc" = "RC=124" ] || { echo "FAIL: did not keep running until Ctrl+C"; fail=1; }
  if [ "$mode" = --color ]; then
    [ "$blocks" -ge 1000 ] && [ "$colours" -ge 1000 ] || { echo "FAIL: no colour picture"; fail=1; }
  else
    [ "$blocks" -eq 0 ] && [ "$colours" -eq 0 ] || { echo "FAIL: character mode printed colour"; fail=1; }
  fi
  rm -f "$LOG"
done
exit $fail
