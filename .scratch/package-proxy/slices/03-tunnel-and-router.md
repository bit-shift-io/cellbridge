Status: done
Complexity: 8 (design 2, scope 2, tests 2, hazards 2)
MCP: none

# Tunnel the proxy to the router and use it in setup

## What to build
- Router: `provision.sh feeds` lists opkg feed hosts; check/register honour `CELLBRIDGE_PROXY` (exports `https_proxy`, proxy-aware reachability check).
- Core: on exit 75 with missing packages, open an SSH reverse forward to the proxy, then check and register with the proxy; no mobile data stops with a clear message.
- Nothing starts when the router has internet or every package.

## Files to create/modify
- router/cellbridge-provision.sh, router/README.md, router/tests/test_install.py
- rust/src/provisioning.rs

## Test approach
- Router sandbox: feeds output; proxy env reaches opkg; offline check passes only via the proxy.
- Rust fake SSH server: reverse forward request, fetch through the channel, register with the proxy variable.

## Acceptance criteria
- [ ] Offline router with missing packages registers through the proxy.
- [ ] Online or fully provisioned routers never open the tunnel.

## Blocked by
01, 02

## Gotchas
- The existing `internet_works` uses `--noproxy '*'`; keep that for the direct check.
- The tunnel and proxy stop when the job ends or is cancelled.
