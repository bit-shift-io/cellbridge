# Replace stale phones from the app

## Problem
- A reinstalled or wiped app gets a new identity, so setup adds a new phone and leaves the old entry.
- Stale entries fill the 8-phone limit and hold priorities; only `revert` removes them.
- After a firmware update, setup takes its backup from an already-configured router, so `revert` restores CellBridge.
- The setup form shows `0.0.0.0` or a blank username on retry.

## Solution
- After SSH login the app lists the router's phones; the user adds a new phone or replaces one.
- Replace reuses the slot (`wgN`, port, subnet) and pre-fills the old priority.
- Setup strips CellBridge-owned entries from a backup taken over an existing install.
- The form defaults to the real gateway, falls back to `192.168.1.1`, and keeps username `root`.

## Out of Scope
- Standalone remove-phone button or `--remove-phone` command.
- Pre-filling or storing the SSH password.
- Recovering unmarked settings (dnsmasq upstream) lost by a firmware flash.

## Cross-cutting Constraints
- Router scripts stay POSIX sh / BusyBox ash.
- App mode keeps stdout for the one `CELLBRIDGE1:` payload; listings use a distinct framed line.
- Login details are never persisted.
- Setup stays idempotent and works offline when packages are installed.

## Acceptance Criteria
- [ ] Registering from a wiped app with Replace leaves one entry for that slot, no extra phone.
- [ ] Add-as-new still works and respects the 8-phone and priority rules.
- [ ] Setup over a half-wiped router leaves a backup with no CellBridge-owned entries.
- [ ] The form shows the gateway, else `192.168.1.1`, and `root` after a retry.

## References
- Glossary: docs/CONTEXT.md
