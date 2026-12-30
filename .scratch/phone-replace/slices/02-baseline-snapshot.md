Status: done
Complexity: 6 (design 2, scope 1, tests 2, hazards 1)
MCP: none

# Clean backup over an existing install

## What to build
- With no backup dir but CellBridge-owned UCI present, `take_snapshot` saves a copy with owned entries removed.
- Owned = `cellbridge_managed` sections, wireguard peers of those, `cellbridge_vpn` zone and forwarding.
- Setup logs that the baseline was reconstructed; no `preexisting-wg0` marker from owned `wg0`.

## Files to create/modify
- router/cellbridge-setup.sh
- router/tests/test_install.py

## Test approach
- Router sandbox: install, delete `/etc/cellbridge-*` files, re-run; saved backup has no owned entries.

## Acceptance criteria
- [ ] Revert after such a re-run removes CellBridge entries.
- [ ] Normal first install and re-runs are unchanged.

## Blocked by
None — can start immediately.

## Gotchas
- Existing `legacy_phone` logic keys off the marker/backup; owned `wg0` with neither must still pass the ownership check.
