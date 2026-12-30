# CellBridge on a Linux phone

On a Linux phone the kernel does what the Android app's userspace gateway
does. `cellbridge-linux` brings up kernel WireGuard to the router and
forwards the router's traffic out of mobile data; the CellBridge app drives
it with the same screens as on Android. The router side (`router/`) is
unchanged.

```
LAN clients ──▶ Flint 3 ──WireGuard over Wi-Fi──▶ cb0 ─▶ table 51900 ─▶ mobile data ─▶ Internet
```

- `cb0` is a WireGuard link, `10.10.10.2/24`, to the router's endpoint. It is
  up only while that endpoint is on a directly connected network, the home
  Wi-Fi, so it sends nothing over mobile data while away.
- Packets arriving on `cb0` are routed by table 51900, not the main table,
  so they leave by mobile data even while the phone's own traffic uses
  Wi-Fi. Its default route is the session's link when it has IPv4, else the
  464XLAT CLAT (`clat`) on an IPv6-only carrier, else unreachable, so the
  router's health checks fail over rather than looping back over Wi-Fi.
- They are masqueraded onto that path, with the TCP MSS clamped to its MTU.

It follows link, address and route changes with `ip monitor`.

## Requirements

- `wireguard-tools`, `iproute2`, `nftables`, and a kernel with WireGuard.
- Mobile data with IPv4, or IPv6 with a CLAT. phonewave's `clat` service
  provides one; the defaults match phonewave's link names (`rmnet_data0`,
  `clat`), and `CELLBRIDGE_CELL` / `CELLBRIDGE_CLAT` override them.

## The app

On Linux the app's backend is this service, not the Rust gateway:

- **On** saves the configuration to `~/.config/cellbridge/phone.conf`
  (owner-only), marks the bridge on, and starts `cellbridge-linux@$USER`;
  **Off** stops it. The polkit rule lets a user's active local session start
  and stop only their own instance, without a password.
- The dashboard reads `/run/cellbridge/status.json`, which the service writes
  every two seconds: state, its reason, the tunnel's byte counters and the
  mobile data path.
- `cellbridge-autostart`, a user unit, starts the bridge again at login if it
  was left on.
- **Set up router over Wi-Fi** works as on Android: the Rust core opens the
  SSH connection to the router itself. Its phone key and host-key pins are
  kept in `~/.config/cellbridge/router-setup.json` (owner-only).
- Without a camera scanner, **Paste router setup** takes the
  `CELLBRIDGE1:{...}` line `cellbridge-setup.sh` prints with its QR.

To build and install from a PC, as `flutter install` does over adb:

    tool/phone-install.sh [--release] [user@phone]

or, to also open the app on the phone afterwards, `./run_linux_phone.sh` from the
project directory (`debug` for a quicker build, `--logs` to follow its log).
`./run_phone.sh` picks that script or `run_adb.sh` by which phone is connected.

It copies the source over ssh, builds on the phone (Flutter does not
cross-build Linux apps for aarch64), and installs the app to `/opt/cellbridge`
with its desktop entry, this directory's service, polkit rule and units, and
enables `cellbridge-autostart`. The phone needs the Flutter SDK (default
`/var/tmp/flutter-sdk`), clang, cmake, ninja, GTK 3 headers, rustup and
wireguard-tools.

By hand: `sudo make install` here, then `systemctl --global enable
cellbridge-autostart`.

## Without the app

1. On the router, run `router/cellbridge-setup.sh` (or `--add-phone`) as for
   the app. It prints the `CELLBRIDGE1:{...}` payload with the QR, including
   `phonePrivateKey`.
2. On the phone, as root:

   ```sh
   install -D -m 600 /dev/null /etc/cellbridge/phone.conf
   echo 'CELLBRIDGE1:{...}' > /etc/cellbridge/phone.conf
   install -D -m 755 cellbridge-linux /usr/lib/cellbridge/cellbridge-linux
   install -m 644 cellbridge-linux.service /etc/systemd/system/
   systemctl enable --now cellbridge-linux
   ```

3. Join the router's Wi-Fi with mobile data on.

## Tested

On a Pixel 5a running Denial (mainline Linux) with a Felix SIM (Vodafone
Australia, IPv6-only, through phonewave's CLAT), against
`rust/target/debug/standin_router` on a Fedora laptop over the phone's USB
network in place of the router: handshake, DNS to 1.1.1.1 (232 ms) and an
HTTP fetch from 1.1.1.1 (38 ms) through the tunnel. Not yet tested against
the Flint 3 itself.
