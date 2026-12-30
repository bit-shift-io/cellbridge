#!/usr/bin/env bash
# Build, install and launch CellBridge on whichever phone is connected:
# an Android phone over adb (run_adb.sh) or a Linux phone over ssh
# (run_linux_phone.sh).
# Usage: run_phone.sh [adb|linux] [release|debug] [--logs]
#   adb, linux   use this kind of phone instead of detecting it
# Anything else is passed on to that script.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
PHONE="${CELLBRIDGE_PHONE:-bronson@10.77.71.2}"

case "${1:-}" in
  adb) shift; exec "$ROOT/run_adb.sh" "$@" ;;
  linux) shift; exec "$ROOT/run_linux_phone.sh" "$@" ;;
  -h|--help) sed -n '2,8p' "$0"; exit 0 ;;
esac

android=0
linux=0
if command -v adb >/dev/null 2>&1 &&
    adb devices 2>/dev/null | awk '$2 == "device" { n++ } END { exit !n }'; then
  android=1
fi
if ssh -n -o BatchMode=yes -o ConnectTimeout=4 "$PHONE" true 2>/dev/null; then
  linux=1
fi

case "$android$linux" in
  10) echo "Found an Android phone (adb)."; exec "$ROOT/run_adb.sh" "$@" ;;
  01) echo "Found a Linux phone ($PHONE)."; exec "$ROOT/run_linux_phone.sh" "$@" ;;
  11) echo "Both an Android phone and a Linux phone are connected." >&2
      echo "Choose one: $0 adb, or $0 linux" >&2 ;;
  *)  echo "No phone found over adb, or over ssh at $PHONE." >&2
      echo "Android: enable USB debugging. Linux: plug it in, or set CELLBRIDGE_PHONE=user@address." >&2
      echo "If ssh asks for a password, detection cannot see the phone: use $0 linux" >&2 ;;
esac
exit 1
