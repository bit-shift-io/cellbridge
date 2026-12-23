#!/bin/sh
# Builds CellBridge on a Linux phone and installs it there, as `flutter
# install` does over adb for Android: the source goes over ssh, the phone
# builds it (it is aarch64; Flutter does not cross-build Linux apps) and
# installs the app, its desktop entry and the bridge service.
#
#     tool/phone-install.sh [--release] [--sudo-stdin] [user@host]
#
# The phone (default bronson@10.77.71.2, or $CELLBRIDGE_PHONE) needs the
# Flutter SDK (default /var/tmp/flutter-sdk, or $PHONE_FLUTTER), clang,
# cmake, ninja, GTK 3 headers, rustup (Cargokit uses it) and wireguard-tools. sudo asks for the
# phone's password on its terminal; with --sudo-stdin it reads it from this
# script's stdin instead, for unattended runs.
set -eu

mode=debug
sudo_stdin=
phone=${CELLBRIDGE_PHONE:-bronson@10.77.71.2}
for arg; do
	case $arg in
	--release) mode=release ;;
	--sudo-stdin) sudo_stdin=1 ;;
	-h|--help) sed -n '2,14p' "$0"; exit 0 ;;
	-*) echo "unknown option $arg" >&2; exit 2 ;;
	*) phone=$arg ;;
	esac
done
# Read before ssh, which would take stdin.
password=
[ -z "$sudo_stdin" ] || IFS= read -r password
flutter=${PHONE_FLUTTER:-/var/tmp/flutter-sdk/bin/flutter}
src=/var/tmp/cellbridge-src
root=$(cd "$(dirname "$0")/.." && pwd)

echo "== sync to $phone:$src"
# tar, as the phone may lack rsync. The phone's build caches are kept;
# everything else is replaced, so deleted files go too.
tar -C "$root" -c \
	--exclude ./build --exclude ./.dart_tool --exclude ./rust/target \
	--exclude ./android/.gradle --exclude ./android/app/build --exclude ./.git . |
	ssh "$phone" "mkdir -p $src && cd $src &&
		find . -mindepth 1 -maxdepth 1 ! -name build ! -name .dart_tool ! -name rust -exec rm -rf {} + &&
		find rust -mindepth 1 -maxdepth 1 ! -name target -exec rm -rf {} + 2>/dev/null; tar -x"

echo "== build ($mode) on the phone"
ssh -n "$phone" "cd $src && $flutter pub get >/dev/null && $flutter build linux --$mode"

echo "== install"
if [ "$sudo_stdin" ]; then
	printf '%s\n' "$password" | ssh "$phone" "sudo -S -p '' sh $src/tool/phone-install-root.sh $src $mode"
else
	ssh -t "$phone" "sudo sh $src/tool/phone-install-root.sh $src $mode"
fi
