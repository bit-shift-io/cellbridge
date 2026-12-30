#!/usr/bin/env bash
# Run CellBridge on the desktop (Flutter Linux runner).
# Extra args go to flutter (e.g. ./run.sh --release).
# Adapted from qlaunch/pige (bitshift, MIT).
set -euo pipefail
cd "$(dirname "$0")"

# A desktop session normally exports these; fill them in for a bare shell.
if [[ -z "${XDG_RUNTIME_DIR:-}" ]]; then
  export XDG_RUNTIME_DIR="/run/user/$(id -u)"
fi
if [[ -z "${WAYLAND_DISPLAY:-}" && -S "$XDG_RUNTIME_DIR/wayland-1" ]]; then
  export WAYLAND_DISPLAY=wayland-1
fi

exec flutter run -d linux "$@"
