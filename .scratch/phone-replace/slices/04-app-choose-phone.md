Status: done
Complexity: 7 (design 2, scope 2, tests 2, hazards 1)
MCP: none

# App: choose Add or Replace

## What to build
- After login and upload, Rust runs `list-phones`, pauses at stage `choosePhone` with the list.
- UI shows the phones with **Add as new** (default) or **Replace**; Replace pre-fills the priority.
- Continuing resumes registration with the choice.

## Files to create/modify
- rust/src/provisioning.rs
- lib/src/router_setup_api.dart
- lib/src/router_setup_screen.dart
- test/router_setup_screen_test.dart

## Test approach
- Rust test server: list reply, resume with replace, empty router skips the stage.
- Widget: list renders, default is Add, Replace updates priority.

## Acceptance criteria
- [ ] Empty router skips the choice.
- [ ] Retry reuses the same identity, never double-registers.

## Blocked by
03

## Gotchas
- Retry and cancel paths must still clear the staged scripts and password.
