# Simpler Interface Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make router setup the app's front door, hide the technical settings under Advanced, give the home screen one unified card, and replace the bare "Error" with a plain headline and fix.

**Architecture:** A thin layer of new screens (`SettingsScreen`, `HomeWifiScreen`) and a not-configured home state in `Dashboard` sits above the existing `ConfigScreen`, which becomes the Advanced page with its Wi-Fi block removed. Error wording comes from one Rust function, `explain_bridge_error`, that the Dashboard calls through an injectable seam (core decides, skin renders).

**Tech Stack:** Flutter/Dart, Rust (flutter_rust_bridge 2.13, regenerate with `flutter_rust_bridge_codegen generate`), Kotlin (Android channel).

**Spec:** `docs/superpowers/specs/2026-12-30-simpler-interface-design.md`

## Global Constraints

- Rust core owns decisions and defaults; Dart renders (docs/memory/core-decides-skin-renders.md).
- `ConfigScreen`'s key-handling logic and fields stay unchanged; only its Wi-Fi block and the pattern save are removed.
- Android and Linux share screens. Linux has no location permission; Linux's not-configured home offers **Set up router** and **Paste setup**; Android offers **Set up router** and **Scan QR**.
- "Not configured" means no saved WireGuard config (`SettingsStore.load()` returns null), however it was created.
- Only action button: **Open Wi-Fi settings**, Android only. Denied permission: stop with one explanation and **Open app settings**.
- Existing keys used by tests stay (`connect-toggle`, `status-text`, `last-error`, `open-config`, `config-*`).
- Verification commands: `flutter analyze`, `flutter test`, `cargo test --manifest-path rust/Cargo.toml --lib`, and `JAVA_HOME=/usr/lib/jvm/java-25-openjdk ./gradlew :app:testDebugUnitTest` (run in `android/`).

## Review Focus

- A raw error the core does not recognise (empty string, `null`, unknown text) still shows "Needs attention" with the raw detail, never a blank or a crash. Pinned in Task 1 and 2.
- Saving Home Wi-Fi never alters the WireGuard config and saving the config never alters the patterns. Pinned in Task 4.
- An empty Home Wi-Fi field is a valid save ("blank allows no networks"). Pinned in Task 4.
- Router setup cancelled (screen returns null) leaves the home screen unchanged. Pinned in Task 6.
- Permission denied stops setup before `RouterSetupScreen` opens. Pinned in Task 6.

---

### Task 1: Core error explanation

**Files:**
- Create: `rust/src/error_help.rs`
- Modify: `rust/src/lib.rs` (add `pub mod error_help;`), `rust/src/api.rs`, regenerate `lib/src/rust/*`
- Test: inline `#[cfg(test)]` in `error_help.rs`

**Interfaces:**
- Produces (Rust): `pub struct ErrorHelp { pub headline: String, pub fix: String, pub action: Option<String>, pub detail: String }` and `pub fn explain(raw: Option<&str>) -> ErrorHelp`. `action` is `"openWifiSettings"` or `None`.
- Produces (API): `pub fn explain_bridge_error(raw: Option<String>) -> ErrorHelp` in `api.rs`; Dart gets `explainBridgeError({String? raw})`.

- [ ] **Step 1: Write the failing tests** in `error_help.rs`: `waiting_for_home_wifi_asks_to_join_the_home_network` (raw `"Waiting for home Wi-Fi"` gives headline `"Waiting for your home Wi-Fi"`, `action == Some("openWifiSettings")`, fix mentions turning the hotspot off); `a_handshake_timeout_points_at_the_router` (raw containing `"handshake"`: headline `"Can't reach the router"`, fix mentions the router being on and set up, `action == None`); `no_configuration_asks_to_set_up` (raw `"No configuration saved yet."`: headline `"Not set up yet"`); `unknown_text_needs_attention_and_keeps_the_detail` (raw `"boom"`: headline `"Needs attention"`, detail `"boom"`); `none_and_empty_need_attention` (`None` and `""` give headline `"Needs attention"`, detail `""`).
- [ ] **Step 2: Run** `cargo test --manifest-path rust/Cargo.toml --lib error_help`. Expected: FAIL, module missing.
- [ ] **Step 3: Implement** `explain` in `rust/src/error_help.rs`: case-insensitive `contains` checks in the order above, `detail` always the trimmed raw text. Add the module to `lib.rs` and `explain_bridge_error` to `api.rs`; run `flutter_rust_bridge_codegen generate`.
- [ ] **Step 4: Run** the same cargo test, then the full `cargo test --lib`. Expected: PASS, no other failures.
- [ ] **Step 5: Commit** `rust/src/error_help.rs rust/src/lib.rs rust/src/api.rs lib/src/rust` with message `core: explain bridge errors in plain words`.

### Task 2: Unified home card and readable errors

**Files:**
- Modify: `lib/src/dashboard.dart`
- Test: `test/dashboard_test.dart`

**Interfaces:**
- Consumes: Task 1's `explainBridgeError` / `ErrorHelp` (import `rust/error_help.dart`; the generated type name follows the Rust struct).
- Produces: `Dashboard` gains `final Future<ErrorHelp> Function(String? raw) explain` (default `(raw) => rust.explainBridgeError(raw: raw)`) and `final Future<void> Function(String action)? onAction` (null hides action buttons), plus `final Widget? notConfigured` (shown instead of the status card when `config()` is null and the bridge is idle; Task 6 supplies it).

- [ ] **Step 1: Write failing tests** in `dashboard_test.dart`: `status counters and connect button share one card` (the `status-text`, `bytes-download`, and `connect-toggle` finders share one `Card` ancestor, in that vertical order); `an error shows headline, fix and detail inside that card` (injected `explain` returns headline `"Waiting for your home Wi-Fi"`; the widgets with keys `error-headline`, `error-fix`, `last-error` (detail) are descendants of the card); `the error state label reads Needs attention`; `an action button appears only when onAction is set` (tap `error-action` calls `onAction('openWifiSettings')`); `not configured shows the notConfigured widget and hides the toggle`.
- [ ] **Step 2: Run** `flutter test test/dashboard_test.dart`. Expected: FAIL.
- [ ] **Step 3: Implement** in `dashboard.dart`: one `Card` containing status `ListTile`, error block (when present), the five stat rows, then the Connect/Disconnect button last. Resolve the help with `widget.explain(errorText)` in a small `FutureBuilder`; label `BridgeState.error` as `"Needs attention"`. Update existing dashboard tests that assert layout order or the `Error` label.
- [ ] **Step 4: Run** `flutter test test/dashboard_test.dart` and `flutter analyze`. Expected: PASS, no issues.
- [ ] **Step 5: Commit** `lib/src/dashboard.dart test/dashboard_test.dart`, message `home: one unified card with plain error text`.

### Task 3: Android settings shortcuts

**Files:**
- Modify: `android/app/src/main/kotlin/dev/cellbridge/BridgeChannel.kt`, `lib/src/android_bridge.dart`
- Test: `test/android_bridge_test.dart`

**Interfaces:**
- Produces (Kotlin channel `dev.cellbridge/bridge`): methods `openWifiSettings` (starts `Settings.ACTION_WIFI_SETTINGS`) and `openAppSettings` (starts `Settings.ACTION_APPLICATION_DETAILS_SETTINGS` for the app's package).
- Produces (Dart, on `AndroidBridgeApi`): `Future<void> openWifiSettings()`, `Future<void> openAppSettings()`, `Future<String> wifiPermissionStatus()` (invokes the existing `wifiPermissionStatus`; returns `"ready"` when granted).

- [ ] **Step 1: Write failing tests** in `android_bridge_test.dart` using the existing mock method channel: each of the three calls invokes the named channel method and `wifiPermissionStatus` returns the mock's string.
- [ ] **Step 2: Run** `flutter test test/android_bridge_test.dart`. Expected: FAIL.
- [ ] **Step 3: Implement** the Dart methods and the two Kotlin cases next to `batterySettings`.
- [ ] **Step 4: Run** `flutter test test/android_bridge_test.dart`, then `./gradlew :app:compileDebugKotlin` in `android/` with the JDK above. Expected: PASS and BUILD SUCCESSFUL.
- [ ] **Step 5: Commit** both files and the test, message `android: shortcuts to Wi-Fi and app settings`.

### Task 4: Home Wi-Fi page

**Files:**
- Create: `lib/src/home_wifi_screen.dart`, `test/home_wifi_screen_test.dart`
- Modify: `lib/src/config_screen.dart` (remove the Wi-Fi field, permission text/button, `_homeWifi`, `_homeWifiLoaded`, the `saveHomeWifiPatterns` call and the `requestWifiPermissions` parameter), `test/config_screen_test.dart` (remove or rewrite the home-Wi-Fi widget tests that find `config-home-wifi` / `config-wifi-permissions`; keep the pure `SettingsStore` pattern test)

**Interfaces:**
- Produces: `class HomeWifiScreen extends StatefulWidget` with `HomeWifiScreen({required SettingsStore store, Future<void> Function()? requestPermissions, Future<String> Function()? permissionStatus, Future<void> Function()? openAppSettings})`. Keys: `home-wifi-names`, `home-wifi-permission`, `home-wifi-save`.

- [ ] **Step 1: Write failing tests** in `home_wifi_screen_test.dart`: `shows the saved names` (store has `"spud*, cabin"`); `save writes only the patterns` (after save the store's loaded config is unchanged and `loadHomeWifiPatterns()` returns the new text); `an empty field can be saved`; `permission button calls requestPermissions`; `status text other than ready is shown with an Open app settings button`; `without permission callbacks (Linux) the permission block is absent`. In `config_screen_test.dart`: `saving the configuration leaves the stored patterns untouched`.
- [ ] **Step 2: Run** `flutter test test/home_wifi_screen_test.dart test/config_screen_test.dart`. Expected: FAIL.
- [ ] **Step 3: Implement** `HomeWifiScreen` (load via `store.loadHomeWifiPatterns()`, save via `store.saveHomeWifiPatterns`, pop on save) and strip the Wi-Fi block and pattern handling from `ConfigScreen`; keep every key-related field and its logic.
- [ ] **Step 4: Run** `flutter test` (all) and `flutter analyze`. Expected: PASS, no issues.
- [ ] **Step 5: Commit** the new screen, `config_screen.dart` and the tests, message `settings: home Wi-Fi gets its own page`.

### Task 5: Settings list

**Files:**
- Create: `lib/src/settings_screen.dart`, `test/settings_screen_test.dart`

**Interfaces:**
- Consumes: `HomeWifiScreen` (Task 4), `ConfigScreen` (existing constructor), `DiagnosticsScreen`.
- Produces: `class SettingsScreen extends StatelessWidget` with `SettingsScreen({required String routerSummary, required Future<void> Function() onRouter, required VoidCallback onHomeWifi, required VoidCallback onAdvanced, VoidCallback? onDiagnostics})`. Rows keyed `settings-router`, `settings-home-wifi`, `settings-advanced`, `settings-diagnostics` (row only when `onDiagnostics != null`, shown inside the Advanced section label, i.e. listed beneath Advanced). Navigation wiring stays in `main.dart` (Task 6) so the screen is pure and testable.

- [ ] **Step 1: Write failing tests**: shows the three rows with the router summary text; tapping each row calls its callback; diagnostics row absent when `onDiagnostics` is null.
- [ ] **Step 2: Run** `flutter test test/settings_screen_test.dart`. Expected: FAIL.
- [ ] **Step 3: Implement** a `ListView` of `ListTile`s with chevrons.
- [ ] **Step 4: Run** the test and `flutter analyze`. Expected: PASS.
- [ ] **Step 5: Commit** both files, message `settings: short list of Router, Home Wi-Fi and Advanced`.

### Task 6: Setup entry and wiring

**Files:**
- Create: `lib/src/get_started.dart`, `test/get_started_test.dart`
- Modify: `lib/main.dart`, `test/widget_test.dart`

**Interfaces:**
- Consumes: `Dashboard.notConfigured`, `Dashboard.explain/onAction` (Task 2); `AndroidBridgeApi.openWifiSettings/openAppSettings/wifiPermissionStatus/requestWifiPermissions` (Task 3); `SettingsScreen`, `HomeWifiScreen` (Tasks 4-5).
- Produces: `class GetStarted extends StatelessWidget` with `GetStarted({required Future<void> Function() onSetupRouter, VoidCallback? onSecondary, String? secondaryLabel})`, keys `get-started-setup` and `get-started-secondary`. In `main.dart`, `_setUpRouter()` runs: if on Android and `wifiPermissionStatus() != 'ready'`, call `requestWifiPermissions()`, re-read the status, and if still not `'ready'` show a message with an **Open app settings** action and return without opening setup; otherwise push `RouterSetupScreen` (as `ConfigScreen.setupRouter` does today); a non-null result is stored in `_config` and a "Router set up" snackbar is shown; null leaves state unchanged.

- [ ] **Step 1: Write failing tests**: `GetStarted` shows the setup button and the optional secondary (Linux "Paste setup", Android "Scan QR"); `widget_test.dart`: first launch with no config shows `get-started-setup` and not `connect-toggle`, and no longer auto-opens `ConfigScreen`; the app bar has `open-config` but no Diagnostics icon; tapping settings opens the list, and Advanced opens `ConfigScreen`; a setup that returns null leaves the get-started view showing; a denied permission never opens `RouterSetupScreen`.
- [ ] **Step 2: Run** `flutter test test/get_started_test.dart test/widget_test.dart`. Expected: FAIL.
- [ ] **Step 3: Implement** `GetStarted`; in `main.dart` remove `_autoOpenConfig`, replace the app-bar actions with the single settings icon opening `SettingsScreen` (Router row runs `_setUpRouter`; Home Wi-Fi pushes `HomeWifiScreen`; Advanced pushes `ConfigScreen` with its current wiring minus `requestWifiPermissions`; Diagnostics callback only on Android); pass `notConfigured: GetStarted(...)`, `onAction` handling `openWifiSettings`, and the router summary (saved Wi-Fi names plus endpoint host, or "Not set up").
- [ ] **Step 4: Run** `flutter test` (all), `flutter analyze`, `cargo test --manifest-path rust/Cargo.toml --lib`, and the Android unit tests. Expected: all PASS; the only permitted failures are the two kernel-routing Rust tests that need privileges and failed before this work.
- [ ] **Step 5: Commit** everything, message `home: router setup first, settings simplified, diagnostics under Advanced`.

### Task 7: Check on the device

**Files:** none changed unless a defect is found.

- [ ] **Step 1:** Build and install with `./run_adb.sh release` (the Pixel 8 is the only attached device; confirm the printed model).
- [ ] **Step 2:** Walk through with the user: fresh state shows **Set up router**; permission prompt appears first; after setup the home screen shows the connected card in one block; with Wi-Fi off the status says "Waiting for your home Wi-Fi" with **Open Wi-Fi settings**; Settings lists Router, Home Wi-Fi, Advanced; Diagnostics is reachable only under Advanced.
- [ ] **Step 3:** Fix anything found test-first, re-run the Task 6 verification commands, and push after the user agrees.
