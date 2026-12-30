#!/usr/bin/env bash
# Build, install and launch the CellBridge Android app on a connected device.
# Usage: run_adb.sh [release|debug] [--logs]
#   release (default)  optimized arm64 APK; what you want to judge real behavior
#   debug              faster to build, but the Rust code is unoptimized
#   --logs             after launching, tail the app's log
# Needs no internet: everything is built from local sources and caches.
# Set ANDROID_SERIAL to pick a device when several are attached.
# Adapted from qlaunch/pige (bitshift, MIT).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
APP_ID=dev.cellbridge.cellbridge

MODE=release
LOGS=0
for arg in "$@"; do
  case "$arg" in
    release|debug) MODE="$arg" ;;
    --logs) LOGS=1 ;;
    *) echo "Usage: $0 [release|debug] [--logs]" >&2; exit 2 ;;
  esac
done

if ! command -v adb >/dev/null 2>&1; then
  echo "adb not found in PATH." >&2
  exit 1
fi

# Fail clearly when nothing is attached, before the slow build.
if ! adb get-state 1>/dev/null 2>&1; then
  echo "No Android device attached (or several: set ANDROID_SERIAL)." >&2
  echo "Connect one and enable USB debugging." >&2
  exit 1
fi
adb wait-for-device
SERIAL="$(adb get-serialno)"
MODEL="$(adb -s "$SERIAL" shell getprop ro.product.model | tr -d '\r')"
echo "Device: $SERIAL ($MODEL)"

# The Android build needs a full JDK (with javac) of version 17-25. Use
# JAVA_HOME if it qualifies, otherwise the first installed one that does.
pick_jdk() {
  local candidate
  for candidate in "${JAVA_HOME:-}" /opt/jbr-21 \
      /usr/lib/jvm/java-21-openjdk /usr/lib/jvm/java-17-openjdk \
      /usr/lib/jvm/java-25-openjdk; do
    if [[ -n "$candidate" && -x "$candidate/bin/javac" ]]; then
      echo "$candidate"
      return 0
    fi
  done
  return 1
}
if ! JAVA_HOME="$(pick_jdk)"; then
  echo "No JDK with javac found. Install one, e.g.:" >&2
  echo "  sudo dnf install java-25-openjdk-devel" >&2
  exit 1
fi
export JAVA_HOME
echo "JDK: $JAVA_HOME"

cd "$ROOT"
if [ "$MODE" = debug ]; then
  echo "run_adb: building a DEBUG build: the Rust code is unoptimized." >&2
fi
bash "$ROOT/scripts/build.sh" "$MODE"
APK="$ROOT/build/app/outputs/apk/$MODE/app-$MODE.apk"

# -r keeps the app's saved keys and settings (needs the same signing key).
adb -s "$SERIAL" install -r "$APK"
adb -s "$SERIAL" shell am start -W -n "$APP_ID/.MainActivity"

if [ "$LOGS" = 1 ]; then
  exec adb -s "$SERIAL" logcat -s cellbridge CellBridge
fi
