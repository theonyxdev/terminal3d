#!/usr/bin/env bash
# Checks the Linux build in a real pseudo-terminal: the classic cube draws, colours come out, Ctrl+C gives the cursor
# back; the engine window reads keys, loads a model, quits on q and gives the terminal back.
# Exits non-zero on any failure (CI runs it before a release).
#   bash test_linux.sh [path/to/terminal3d]
set -u
cd "$(dirname "$0")"
BIN="${1:-./target/x86_64-unknown-linux-musl/release/terminal3d}"
# Ubuntu 26.04's uutils timeout can return 130 on Ctrl+C even when the child
# restores the terminal and exits 0. Prefer GNU timeout to check the child's status.
TIMEOUT="$(command -v gnutimeout || command -v timeout)" || {
  echo "FAIL: timeout not found"
  exit 1
}
"$TIMEOUT" --version | head -1
echo "binary: $BIN"; file "$BIN" 2>/dev/null || true
fail=0
for mode in --chars --color; do
  LOG=$(mktemp)
  script -qec "\"$TIMEOUT\" -s INT 1.5 $BIN $mode; echo RC=\$?" "$LOG" >/dev/null
  frames=$(grep -ao $'\x1b\\[H' "$LOG" | wc -l)
  blocks=$(grep -ao $'\xe2\x96\x80' "$LOG" | wc -l)
  colours=$(grep -ao $'\x1b\\[38;2;' "$LOG" | wc -l)
  cursor=$(tail -c 400 "$LOG" | grep -ac $'\x1b\\[?25h')
  rc=$(grep -ao 'RC=[0-9]*' "$LOG" | tail -1)
  echo "mode $mode: frames $frames, half blocks $blocks, colour codes $colours, cursor restored $cursor, $rc"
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
# The engine window: keys go in through the pseudo-terminal. tab, then o + a path typed key by key + Enter, then q.
# (A path that arrives in one piece counts as a dropped file, so the path is typed one key at a time.)
LOG=$(mktemp)
{ sleep 1; printf '	'; sleep 0.5; printf 'o'; sleep 0.3; for c in m o d e l s / p y r a m i d . o b j; do printf %s "$c"; sleep 0.02; done; printf '
'; sleep 0.8; printf 'q'; sleep 1; } |
  script -qec "stty cols 120 rows 40; \"$TIMEOUT\" --foreground 10 $BIN; echo RC=\$?; stty -a | grep -o -- '-\?icanon' | head -1" "$LOG" >/dev/null
frames=$(grep -ao $'\e\[?2026h' "$LOG" | wc -l)   # every frame starts with it, even when only a few cells changed
sphere=$(grep -ac '▶ 2 sphere' "$LOG")   # the panel marks the current model
loaded=$(grep -ac 'loaded pyramid: 6 triangles' "$LOG")
back=$(tail -c 600 "$LOG" | grep -ac $'\[?1049l')
rc=$(grep -ao 'RC=[0-9]*' "$LOG" | tail -1)
canon=$(grep -ao -- '-\?icanon' "$LOG" | tail -1)
echo "engine window: frames $frames, tab->sphere $sphere, model loaded $loaded, screen given back $back, $rc, after: $canon"
[ "$frames" -ge 20 ] || { echo "FAIL: engine window: too few frames"; fail=1; }
[ "$sphere" -ge 1 ] || { echo "FAIL: tab did not switch the model"; fail=1; }
[ "$loaded" -ge 1 ] || { echo "FAIL: o + path did not load the model"; fail=1; }
[ "$back" -ge 1 ] || { echo "FAIL: q did not give the screen back"; fail=1; }
[ "$rc" = "RC=0" ] || { echo "FAIL: q did not quit cleanly"; fail=1; }
[ "$canon" = "icanon" ] || { echo "FAIL: the terminal was left in raw mode"; fail=1; }
rm -f "$LOG"
# Ctrl+C in the engine window: the signal handler must give the screen and the keyboard back too.
LOG=$(mktemp)
{ sleep 1; printf ''; sleep 1; } |
  script -qec "stty cols 120 rows 40; \"$TIMEOUT\" --foreground 10 $BIN; echo RC=\$?; stty -a | grep -o -- '-\?icanon' | head -1" "$LOG" >/dev/null
back=$(tail -c 600 "$LOG" | grep -ac $'\[?1049l')
rc=$(grep -ao 'RC=[0-9]*' "$LOG" | tail -1)
canon=$(grep -ao -- '-\?icanon' "$LOG" | tail -1)
echo "engine window, Ctrl+C: screen given back $back, $rc, after: $canon"
[ "$back" -ge 1 ] && [ "$rc" = "RC=0" ] && [ "$canon" = "icanon" ] || { echo "FAIL: Ctrl+C did not restore the terminal"; fail=1; }
rm -f "$LOG"
exit $fail
