#!/bin/sh
# The root half of phone-install.sh, run on the phone:
#     phone-install-root.sh SRC MODE
# Installs the built bundle to /opt/cellbridge, its desktop entry and icon,
# and the bridge service (linux/system), and restarts a running bridge.
set -eu
src=$1 mode=$2
bundle=$src/build/linux/arm64/$mode/bundle
[ -x "$bundle/cellbridge" ] || { echo "no build at $bundle" >&2; exit 1; }

rm -rf /opt/cellbridge.new
cp -a "$bundle" /opt/cellbridge.new
rm -rf /opt/cellbridge
mv /opt/cellbridge.new /opt/cellbridge
install -Dm644 "$src/linux/system/dev.cellbridge.cellbridge.desktop" \
	/usr/share/applications/dev.cellbridge.cellbridge.desktop
install -Dm644 "$src/assets/app_icon.svg" \
	/usr/share/icons/hicolor/scalable/apps/dev.cellbridge.cellbridge.svg
make -s -C "$src/linux/system" install
systemctl daemon-reload
systemctl --global enable cellbridge-autostart.service
# A running bridge takes the new service script.
for unit in $(systemctl list-units --plain --no-legend --state=active 'cellbridge-linux@*' | cut -d' ' -f1); do
	systemctl restart "$unit"
done
echo "installed /opt/cellbridge ($mode)"
