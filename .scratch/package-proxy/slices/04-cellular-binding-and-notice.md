Status: done
Complexity: 5 (design 1, scope 2, tests 1, hazards 1)
MCP: none

# Mobile data on Android, and the data notice

## What to build
- Android binds the process to the cellular network while router setup runs and releases it afterwards.
- Setup screen shows a line stating the possible data use; the figure comes from the core.
- Docs describe the behaviour.

## Files to create/modify
- android/app/src/main/kotlin/dev/cellbridge/RouterSetupChannel.kt
- rust/src/api.rs, lib/src/router_setup_screen.dart
- router/README.md

## Test approach
- Kotlin unit test for bind/unbind ordering with a fake binder; widget test for the notice.

## Acceptance criteria
- [ ] Binding is released on success, error and cancel.
- [ ] The notice appears before setup starts.

## Blocked by
03
