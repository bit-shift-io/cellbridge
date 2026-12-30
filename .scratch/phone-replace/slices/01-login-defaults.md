Status: done
Complexity: 2 (design 0, scope 1, tests 1, hazards 0)
MCP: none

# Login form defaults and gateway

## What to build
- Gateway lookup skips unspecified (`0.0.0.0`) hops and prefers the default route.
- Fallback address is `192.168.1.1`; clearing login resets username to `root`, empties password.
- Password field carries autofill hints.

## Files to create/modify
- android/app/src/main/kotlin/dev/cellbridge/RouterSetupChannel.kt
- lib/src/router_setup_api.dart
- lib/src/router_setup_screen.dart
- android/app/src/test/kotlin/dev/cellbridge/RouterSetupStoreTest.kt
- test/router_setup_screen_test.dart, test/linux_router_setup_test.dart

## Test approach
- Kotlin: unspecified-gateway list yields the real gateway; none yields null.
- Widget: username is `root` after a retry; fallback is `192.168.1.1`.

## Acceptance criteria
- [ ] `0.0.0.0` is never shown as the address.
- [ ] Username stays `root` after error, cancel and success.

## Blocked by
None — can start immediately.
