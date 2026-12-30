Status: done
Complexity: 6 (design 2, scope 1, tests 2, hazards 1)
MCP: none

# Package proxy core

## What to build
- A proxy module that serves one HTTP request: HTTPS `GET <url>` for an allowed host, relayed with `Content-Length`.
- Allowlist of hosts, per-request and total size caps, timeouts; everything else gets 403/405/413/502.
- Fetching goes through a trait so tests use a fake; the real fetcher uses rustls with bundled roots.

## Files to create/modify
- rust/Cargo.toml
- rust/src/package_proxy.rs, rust/src/lib.rs

## Test approach
- Fake fetcher over a real loopback listener: allowed GET, disallowed host, non-GET, non-https, oversize, upstream failure, total cap.

## Acceptance criteria
- [ ] Only allowed hosts are fetched; caps enforced.
- [ ] A manual ignored test fetches a real index.

## Blocked by
None — can start immediately.
