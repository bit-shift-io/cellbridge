# Progress — phone-replace

## Project mechanics
Test: cd /home/bronson/Projects/cellbridge && python3 -I -m unittest router.tests.test_install router.tests.test_failover && cargo test --manifest-path rust/Cargo.toml && flutter test
Type-check: flutter analyze
Lint: none configured

Baseline before changes: router test_kernel_routing has 2 failures (need kernel routing privileges; failed before this feature).

## Slice 01 — login defaults
- Built: gateway skips 0.0.0.0 hops and prefers default routes; fallback 192.168.1.1; username resets to root; autofill hints.
- Files touched: RouterSetupChannel.kt, router_setup_api.dart, router_setup_screen.dart, 3 test files.
- New exports/interfaces: none.
- Conventions confirmed: Kotlin tests run via `./gradlew :app:testDebugUnitTest --tests ...` with JAVA_HOME=java-25-openjdk; output lands in build/app/test-results (not android/app/build).
- Surprises: none.
- Built by: inline.

## Slice 02 — baseline snapshot
- Built: `strip_owned_from_backup` in setup removes cellbridge_managed sections and owned wireguard peers from a first-run backup; preexisting-wg0 now checks the backup copy.
- Files touched: router/cellbridge-setup.sh, router/tests/test_install.py.
- New exports/interfaces: none.
- Conventions confirmed: router tests run per-file with `python3 -I -m unittest discover -s router/tests -p test_install.py` (~6 min; use -k for subsets).
- Surprises: setup also edits wan metric unmarked, so the stripped baseline is not byte-equal to the original (accepted limitation).
- Built by: inline.

## Slice 03 — router list/replace
- Built: provision `list-phones [KEY]` (framed JSON, no secrets, `current` flag) and `register KEY PRIORITY [REPLACE_IF]`; setup `--replace wgN` reuses the slot and rotates the preshared key.
- Files touched: router/cellbridge-provision.sh, router/cellbridge-setup.sh, router/README.md, router/tests/test_install.py.
- New exports/interfaces: `CELLBRIDGE-PHONES:{"phones":[{interface,priority,label,handshakeAgeSeconds,current}]}`.
- Surprises: `current` flag added beyond the plan so re-running setup on a registered phone skips the choice.
- Built by: inline.

## Slice 04 — app choose phone
- Built: Rust `choosePhone` stage (list, pause, resume with `phoneChoice`), Android channel + Linux API pass-through, screen list with Add/Replace and priority suggestion.
- Files touched: rust/src/provisioning.rs, rust/src/api.rs, lib/src/router_setup_screen.dart, lib/src/router_setup_api.dart, RouterSetupChannel.kt, tests.
- Conventions confirmed: widget tests scroll options into view before tapping.
- Surprises: legacy priorities above 10 cannot be offered, so the screen suggests the lowest free 1-10.
- Built by: inline.
