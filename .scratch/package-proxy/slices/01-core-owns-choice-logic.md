Status: done
Complexity: 6 (design 2, scope 2, tests 1, hazards 1)
MCP: none

# Move phone-choice and address decisions into the core

## What to build
- Snapshot at `choosePhone` carries options (slot, priority, label, age, `suggestedPriority`, `enabled`), `defaultChoice` and a full-router notice.
- The core remembers the sent choice across starts and clears it on error; a core function returns the default router address from a platform gateway.
- The Dart screen only renders options and sends `phoneChoice`; it keeps no priority or limit logic.

## Files to create/modify
- rust/src/provisioning.rs, rust/src/api.rs
- lib/src/router_setup_screen.dart, lib/src/router_setup_api.dart
- test/router_setup_screen_test.dart

## Test approach
- Rust: suggested priority for free, taken and legacy (>10) priorities; full router; default address filtering.
- Widget: renders given options; selecting sends the choice and the option's suggested priority.

## Acceptance criteria
- [ ] No priority, limit or address logic remains in Dart.
- [ ] Existing behaviour and tests still pass.

## Blocked by
None — can start immediately.
