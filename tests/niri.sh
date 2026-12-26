#!/bin/bash

# Runs a collie-screensaver binary on a real Niri, inside a virtual X display,
# and fails unless it keeps drawing frames. Niri holds the buffer it is showing
# until the next one arrives, unlike Hyprland, so a screensaver that waits for
# its buffer back stops on its first frame.
#
#   tests/niri.sh path/to/collie-screensaver

set -euo pipefail

binary=$(realpath "$1")
work=$(mktemp -d)
export XDG_RUNTIME_DIR=$work/run LIBGL_ALWAYS_SOFTWARE=1
mkdir -m 700 "$XDG_RUNTIME_DIR"
pids=()
trap 'kill "${pids[@]}" 2>/dev/null || true; rm -rf "$work"' EXIT

Xvfb :77 -screen 0 1280x800x24 >"$work/xvfb.log" 2>&1 &
pids+=($!)
sleep 2

printf 'hotkey-overlay { skip-at-startup; }\n' >"$work/niri.kdl"
DISPLAY=:77 niri --config "$work/niri.kdl" >"$work/niri.log" 2>&1 &
pids+=($!)

for ((i = 0; i < 40; i++)); do
  socket=$(find "$XDG_RUNTIME_DIR" -maxdepth 1 -name 'wayland-*' -type s -printf '%f\n' | head -1)
  [[ -n $socket ]] && break
  sleep 0.5
done
if [[ -z $socket ]]; then
  cat "$work/niri.log"
  echo "Niri did not start" >&2
  exit 1
fi

# The protocol log says how many frames the screensaver put on screen without
# the test looking at the screen, which would make Niri redraw.
WAYLAND_DISPLAY=$socket WAYLAND_DEBUG=1 "$binary" force --seed 1 >/dev/null 2>"$work/protocol.log" &
pids+=($!)
sleep 5
early=$(grep -c 'wl_surface[@#][0-9]*\.commit' "$work/protocol.log" || true)
sleep 10
late=$(grep -c 'wl_surface[@#][0-9]*\.commit' "$work/protocol.log" || true)

echo "frames after 5 s: $early, after 15 s: $late"
if (( late - early < 50 )); then
  tail -20 "$work/protocol.log"
  tail -5 "$work/niri.log"
  echo "the screensaver stopped drawing on Niri" >&2
  exit 1
fi
