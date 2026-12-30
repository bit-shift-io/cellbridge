# CellBridge

**CellBridge** is a rootless Android app that lets a phone share its **cellular** internet
with a home LAN while staying an ordinary **Wi-Fi client** of the router — so the phone
keeps full LAN access (NAS, printers, local servers) that a hotspot would take away.

It replaces the usual "phone hotspot → second router → Flint 3 WAN" chain with a single
app. The router routes the LAN's internet traffic into a **WireGuard** pipe to the phone;
the phone re-originates it on its cellular radio.

> **Status:** Rust bridge, Android native service, UI and pre-router test tools
> implemented. Phone-side cellular forwarding is verified on a Pixel 8 with 5G;
> Flint 3 router-cutover verification is pending.
> See [`docs/superpowers/specs/2026-10-20-cellbridge-design.md`](docs/superpowers/specs/2026-10-20-cellbridge-design.md),
> [`docs/superpowers/plans/2026-10-20-cellbridge.md`](docs/superpowers/plans/2026-10-20-cellbridge.md)
> and [the Pixel 8 5G results](docs/testing/2026-10-24-pixel8-5g-tunnel-results.md).

## How it works

```
LAN clients ──▶ Flint 3 ──WireGuard over Wi-Fi──▶ Phone ──▶ Cellular ──▶ Internet
```

- The **router** prefers verified internet through the phone's WireGuard tunnel,
  with masquerading. Existing GL.iNet kmwan provides USB-tether then WAN fallback;
  the router automatically returns to CellBridge when tunnel internet recovers.
- The **phone** terminates the tunnel in Rust (`boringtun`) and runs a userspace IPv4
  gateway (`smoltcp`) that terminates TCP and rewrites UDP, re-originating every flow on
  ordinary sockets bound to the cellular network.

Because the phone originates the connections itself, **no root is required** and no
`VpnService`/`tun0` is involved.

## Capabilities and limits

| | |
|---|---|
| **Works** | All TCP and UDP ports — browsing, QUIC, DNS, games, VoIP, torrents |
| **Best-effort** | ICMP echo to the internet |
| **Out of scope** | Raw protocols (GRE/ESP), IPv6, root, USB/Bluetooth tethering |
| **Fallback** | Prefer healthy CellBridge, then USB tether, then WAN; no internet if none works |

## Linux phones

The same app runs on Linux phones. There the kernel does the bridge's work:
[`linux/system/`](linux/system/README.md) has `cellbridge-linux`, a system service that brings
up kernel WireGuard and routes the tunnel out of mobile data, and the app
drives it (on, off, status, byte counts, router setup over SSH). The router
scripts are unchanged; Android keeps its own backend.

## Project structure

* `rust/cellbridge/` — the app (iced, on Android and Linux): screens, theme and component kit, a `Platform` seam.
* `android/` — Kotlin platform layer: foreground service, `ConnectivityManager`, socket binding.
* `rust/cellbridge_core/` — Rust core: `boringtun` tunnel, `smoltcp` gateway, TCP/UDP proxy engine, settings, setup-payload parsing, router setup.
* `router/` — OpenWrt (Flint 3) setup and revert scripts.
* `linux/system/` — the Linux phone service (kernel WireGuard), polkit rule and units.
* `docs/` — the design spec and implementation plan.

For router installation, see [router/README.md](router/README.md). Setup generates
the phone keys so you can run the script, scan its QR, then save/connect in the
app. The phone asks Yes/No before replacing a different existing key pair.

## Test before changing the router

The maintained `standin_router` Rust binary runs on Fedora using normal UDP
sockets. It exercises the real phone service with TCP, UDP and DNS checks without
changing Fedora routes or configuring Flint 3. The Android service owns the Rust
bridge independently of the UI; the app displays its state and diagnostics.

See [the pre-router verification runbook](docs/testing/pre-router-verification.md)
for builds, key exchange, USB-tether preparation and staged device checks.

### Start a Linux WireGuard test peer

From the project directory:

```sh
./linux-wg-peer.sh --peer 'PHONE_PUBLIC_KEY'
```

Use the phone's **Phone public key** from Configuration. The script builds the
peer, creates/reuses an owner-only Linux key, saves the phone public key, and
prints the settings for the app. It chooses the default route's IPv4 source
address; on multi-interface machines, select the shared LAN explicitly with
`--listen 192.168.1.126:51820`.

On later runs, just use `./linux-wg-peer.sh`. Keys live under
`${XDG_STATE_HOME:-$HOME/.local/state}/cellbridge/`, outside the repository.
Keep the terminal open and tap **Test Wi-Fi connection** at the bottom of the
phone's Configuration screen. No SIM, internet, sudo, or kernel WireGuard setup
is needed. Ctrl-C or `quit` stops the peer. Run `./linux-wg-peer.sh --help` for options.

## Hardware

* **Router:** GL.iNet GL-BE9300 (Flint 3), stock firmware, SSH access.
* **Phone:** Google Pixel 8, current Android, unrooted, sideloaded build.
