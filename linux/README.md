# CellBridge on a Linux phone

A Linux phone needs none of the Android app: the kernel does what the app's
userspace gateway does. `cellbridge-linux` brings up kernel WireGuard to the
router from the same setup payload the app scans, and forwards the router's
traffic out of mobile data. The router side (`router/`) is unchanged.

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

## Setup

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
