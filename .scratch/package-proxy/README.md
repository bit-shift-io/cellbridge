# Package proxy: set up a router with no internet

## Problem
- A router with no uplink cannot download packages (ip-full, wg, kmod-wireguard, curl, ca-bundle, qrencode).
- Setup then stops at "waiting for router internet", though the phone being set up has data.
- Decision logic for the setup screens sits in Dart, not the Rust core.

## Solution
- The core proxies the router's package downloads through the phone's internet over the existing SSH session.
- It is automatic: it runs only when the router has no direct internet and packages are missing.
- The setup screen states roughly how much data this may use (up to about 3 MB).
- The core owns the phone choice, suggested priority, default address and retry state; the skin renders.

## Out of Scope
- A general-purpose proxy, or proxying anything but package downloads.
- Bundling package binaries in the app.
- Routers other than OpenWrt `opkg` routers.

## Cross-cutting Constraints
- Rust core decides; the Flutter skin renders and sends choices (see docs/memory).
- The proxy accepts HTTPS `GET` only, for hosts in the router's own opkg feeds, with size caps.
- The proxy listens only on the router's loopback, through the SSH tunnel.
- Login details and key material never appear in logs or snapshots.
- Router scripts stay POSIX sh / BusyBox ash.

## Acceptance Criteria
- [ ] Setup on a router with no internet and missing packages completes using the phone's data.
- [ ] A router with internet, or with all packages, never starts the proxy.
- [ ] Without mobile data, setup stops with a clear message.
- [ ] The screen shows the data estimate; the skin holds no phone-choice or priority logic.

## References
- Glossary: docs/CONTEXT.md
- Convention: docs/memory/core-decides-skin-renders.md
