#!/usr/bin/env bash
# Build, install and launch CellBridge on a Linux phone over ssh.
# Usage: run_linux_phone.sh [release|debug] [--logs] [--sudo-stdin] [user@host]
#   release (default)  optimized build; what you want to judge real behavior
#   debug              faster to build, but the code is unoptimized
#   --logs             after launching, follow the app's and the bridge's log
#   --sudo-stdin       read the phone's sudo password from stdin, not a prompt
# The phone builds the app itself: tool/phone-install.sh lists what it needs.
# Set CELLBRIDGE_PHONE, or give user@host, to use another phone or address
# (default bronson@10.77.71.2, the phone over USB).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
UNIT=cellbridge-app

MODE=release
LOGS=0
SUDO_STDIN=0
PHONE="${CELLBRIDGE_PHONE:-bronson@10.77.71.2}"
for arg in "$@"; do
  case "$arg" in
    release|debug) MODE="$arg" ;;
    --logs) LOGS=1 ;;
    --sudo-stdin) SUDO_STDIN=1 ;;
    -*) echo "Usage: $0 [release|debug] [--logs] [--sudo-stdin] [user@host]" >&2; exit 2 ;;
    *@*) PHONE="$arg" ;;
    *) echo "Usage: $0 [release|debug] [--logs] [--sudo-stdin] [user@host]" >&2; exit 2 ;;
  esac
done

# Fail clearly when the phone is not reachable, before the slow build.
if ! ssh -n -o ConnectTimeout=8 "$PHONE" true; then
  echo "Cannot reach $PHONE over ssh." >&2
  echo "Plug the phone in, or set CELLBRIDGE_PHONE=user@its-wifi-address." >&2
  exit 1
fi
echo "Phone: $PHONE ($(ssh -n "$PHONE" uname -n))"

install_args=("$PHONE")
if [ "$MODE" = release ]; then
  install_args+=(--release)
else
  echo "run_linux_phone: building a DEBUG build: the code is unoptimized." >&2
fi
if [ "$SUDO_STDIN" = 1 ]; then install_args+=(--sudo-stdin); fi
"$ROOT/tool/phone-install.sh" "${install_args[@]}"

# Start it in the phone's desktop session, not in this ssh login, so it stays
# open afterwards. A copy that is already open is the old build: close it.
ssh "$PHONE" sh -s "$UNIT" <<'EOF'
set -eu
unit=$1
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
wayland=
for socket in "$XDG_RUNTIME_DIR"/wayland-*; do
  if [ -S "$socket" ]; then wayland=${socket##*/}; break; fi
done
if [ -z "$wayland" ]; then
  echo "Installed, but no desktop session is running on the phone to open it in." >&2
  exit 1
fi
systemctl --user stop "$unit.service" 2>/dev/null || true
pkill -u "$(id -u)" -f '^/opt/cellbridge/cellbridge' || true
systemd-run --user --quiet --collect --unit="$unit" \
  --setenv=WAYLAND_DISPLAY="$wayland" /opt/cellbridge/cellbridge
sleep 3
if ! systemctl --user is-active --quiet "$unit.service"; then
  echo "CellBridge did not stay open. Its log:" >&2
  journalctl --user -u "$unit" -n 20 --no-pager >&2
  exit 1
fi
echo "CellBridge is open on the phone."
EOF

if [ "$LOGS" = 1 ]; then
  exec ssh -t "$PHONE" "journalctl -f -n 20 _SYSTEMD_USER_UNIT=$UNIT.service + _SYSTEMD_UNIT=cellbridge-linux@\$(id -un).service"
fi
