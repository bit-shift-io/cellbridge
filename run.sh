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

# A terminal opened from a launcher may not have flutter on PATH.
if ! command -v flutter >/dev/null 2>&1; then
  for dir in "$HOME/Projects/flutter/bin" "$HOME/flutter/bin" "$HOME/development/flutter/bin" /opt/flutter/bin; do
    if [[ -x "$dir/flutter" ]]; then PATH="$dir:$PATH"; break; fi
  done
fi
if ! command -v flutter >/dev/null 2>&1; then
  echo "flutter not found. Add its bin directory to PATH." >&2
  exit 1
fi

exec flutter run -d linux "$@"
