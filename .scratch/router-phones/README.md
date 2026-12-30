# Router phones: names, repair, and a Phones screen

## Problem
- A setup cut short (SSH drop) can leave a half-made `wgN` slot that blocks adding phones.
- Slots have no human name from the app, so the Add/Replace list is hard to read.
- No way to reorder phone priority or rename a phone after setup.

## Solution
- The router script undoes an unfinished add (done); marks any leftover slot "unfinished"; the app offers Repair for it.
- The app sends this device's name when it registers; the list shows names.
- A Phones screen lists slots with name, priority, last seen; edit name and priority.

## Out of Scope
- Removing a registered phone from the router.
- Storing the SSH password (it is never saved).
- Changing keys, ports or subnets of existing phones.

## Cross-cutting Constraints
- Core decides, skin renders: validation (name charset, priority 1–10, no duplicate priority) lives in the core.
- Router scripts stay POSIX sh; the router suites (`router/tests`) must pass per file.
- Repair only touches a slot that is in UCI, absent from the inventory, and has no peer. It never touches a registered phone.
- Names use letters, digits, dot, dash, underscore, max 64 (script rule).

## Acceptance Criteria
- [ ] A router with a stale `wg1` can be repaired from the app and then adds a phone.
- [ ] Registered phones show their device name in the Add/Replace list.
- [ ] Phones screen shows slots; renaming and re-prioritising persist on the router.
- [ ] Router suites, Rust tests pass.
