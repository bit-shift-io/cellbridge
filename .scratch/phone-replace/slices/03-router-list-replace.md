Status: done
Complexity: 6 (design 2, scope 1, tests 2, hazards 1)
MCP: none

# Router: list phones and replace one

## What to build
- `cellbridge-provision.sh list-phones` prints one framed `CELLBRIDGE-PHONES:` JSON line: interface, label, priority, last handshake, no key material.
- `register KEY PRIORITY [REPLACE_IF]` rewrites the named slot for the new key, reusing port and subnet.
- Setup gains `--replace wgN`; replacing with a taken priority from another phone still fails.

## Files to create/modify
- router/cellbridge-provision.sh
- router/cellbridge-setup.sh
- router/README.md
- router/tests/test_install.py

## Test approach
- Router sandbox: list output shape and no secrets; replace keeps one entry, new key, old key gone; add-as-new unchanged.

## Acceptance criteria
- [ ] Replace leaves the phone count unchanged and the new key active.
- [ ] Unknown or unmanaged `wgN` is refused.

## Blocked by
02 (shared setup code paths)

## Gotchas
- Monitor must restart after the peer changes.
