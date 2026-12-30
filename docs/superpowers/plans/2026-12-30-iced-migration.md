# Iced Migration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace CellBridge's Flutter UI with an iced app on Android and Linux, removing Flutter from the `iced` branch completely.

**Architecture:** `rust/` becomes a workspace: `cellbridge_core` (today's crate minus the Flutter bridge, plus ported settings, validation, setup-payload, formatting and Linux-bridge logic) and `cellbridge` (the iced app with its own `components/` and `theme`, a `Platform` trait with `desktop` and `android` implementations). Android OS access goes through one Kotlin object called over JNI.

**Tech Stack:** Rust 2024, iced + iced_android (Santuzius forks, tag `iced_android-v0.1.1`), `jni` 0.21, Kotlin, Gradle, Android NDK 28.2.13676358.

**Spec:** `docs/superpowers/specs/2026-12-30-iced-migration-design.md`. Reference apps: `/home/bronson/Projects/pige` (components, theme) and `/home/bronson/Projects/qlaunch` (workspace, Android shell, `scripts/build.sh`). The Flutter app stays on the `main` branch and in git history, so port each Dart file and test **before** Task 11 deletes it.

## Global Constraints

- Branch `iced` only; never touch `main`. Do not push to `main`.
- Package id `dev.cellbridge.cellbridge`, signing config from `android/keystore.properties` (committed shared key), native library name `libcellbridge.so`, arm64-v8a only.
- iced and android-activity pinned exactly as qlaunch's `rust/Cargo.toml`; NDK `28.2.13676358`; JDK with `javac` (17-25).
- Android saved data keeps working with no migration: `EncryptedSharedPreferences` keys and `RouterSetupStore` unchanged.
- Linux settings file is `settings.json` in the app support directory; the desktop Platform reads and writes the same path the Flutter app used.
- Camera QR scan, autofill and TalkBack are not ported (spec non-goals). Paste setup on Linux stays.
- The Rust core decides; `update` functions render state and are unit-tested. No Dart, Flutter or `flutter_rust_bridge` reference may remain at the end (`grep -rIl -i "flutter\|dart" --exclude-dir=.git --exclude-dir=target --exclude-dir=build .` lists only docs that discuss the history).
- Verification gates: `cargo test --manifest-path rust/Cargo.toml --workspace`, `python3 -I -m unittest discover -s router/tests -p test_install.py` (run per file, ~7 min), `./gradlew :app:testDebugUnitTest` in `android/` with `JAVA_HOME=/usr/lib/jvm/java-25-openjdk`. The two kernel-routing Rust tests that need privileges fail without them and failed before this work.

## Review Focus

- A phone upgraded in place from the Flutter APK still shows its saved config and router identity (same store keys). Pinned in Task 2 (record round-trip with the exact existing key names) and Task 9.
- Linux settings written by the Flutter app are read unchanged. Pinned in Task 2 (a fixture `settings.json`).
- The headless service (tile, boot receiver, `BridgeService`) starts with no Activity and no UI. Pinned in Task 9.
- The router-setup Wi-Fi socket descriptor is owned exactly once (Kotlin hands it to Rust). Pinned in Task 9 (existing `RouterSetupStoreTest`/channel tests adapted).
- Bridge or setup errors never crash the UI: unknown text still renders. Pinned in Task 6.

---

### Task 1: Workspace split and the Flutter bridge removed from the core

**Files:**
- Create: `rust/Cargo.toml` (workspace), `rust/cellbridge_core/Cargo.toml`
- Move: `rust/src/*`, `rust/tests/*`, `rust/src/bin/*` into `rust/cellbridge_core/`
- Delete: `rust/src/frb_generated.rs`, `flutter_rust_bridge.yaml`, the `flutter_rust_bridge` dependency and `cfg(frb_expand)` lint
- Modify: `rust/cellbridge_core/src/api.rs` (plain functions, no FRB attributes), `lib.rs`

**Interfaces:**
- Produces: crate `cellbridge_core` (lib name `cellbridge_core`) exposing the existing modules and plain functions: `api::{start_bridge, stop_bridge, status, stats, generate_keypair, derive_public_key, start_router_setup, router_default_address, router_setup_data_use_mb, explain_bridge_error, router_setup_snapshot, cancel_router_setup}` with the same signatures minus FRB-only attributes.

- [ ] **Step 1:** Run `cargo test --manifest-path rust/Cargo.toml --lib` to record the passing baseline (127 tests).
- [ ] **Step 2:** Create the workspace manifest (`members = ["cellbridge_core"]`) and move the crate; keep bins `bridge_launcher` and `standin_router`, and the integration tests.
- [ ] **Step 3:** Remove the FRB module, dependency, lint config and codegen file; strip FRB attributes from `api.rs` (keep the functions).
- [ ] **Step 4:** Run `cargo test --manifest-path rust/Cargo.toml --workspace`. Expected: same counts as the baseline, no FRB references.
- [ ] **Step 5:** Commit `rust/`, `flutter_rust_bridge.yaml`, message `core: workspace split, drop the Flutter bridge`.

### Task 2: Settings, validation and records in the core

**Files:**
- Create: `rust/cellbridge_core/src/settings.rs`; fixtures under `rust/cellbridge_core/tests/fixtures/`
- Port from: `lib/src/settings_store.dart`, tests in `test/config_screen_test.dart` and `test/bridge_api_test.dart` that cover validation and persistence

**Interfaces:**
- Produces: `pub type Record = serde_json::Map<String, serde_json::Value>`; `pub trait SettingsBackend { fn read(&self) -> Result<Option<Record>, String>; fn write(&self, record: Record) -> Result<(), String>; }`; `pub struct FileBackend { .. } impl FileBackend { pub fn new(dir: PathBuf) -> Self }` (file `settings.json`, owner-only permissions); `pub struct SettingsStore<B: SettingsBackend>` with `new(backend)`, `load() -> Result<Option<BridgeConfig>, String>`, `save(&BridgeConfig) -> Result<(), String>` (validates, preserves `homeWifiPatterns`), `home_wifi() -> Result<String, String>` (default `"spud*"` only when absent), `save_home_wifi(&str)`; validators `validate_private_key`, `validate_preshared_key`, `validate_address`, `validate_peer_public_key`, `validate_endpoint`, `validate_mtu(&str)` each `fn(&str) -> Option<String>`; constants `MIN_MTU = 1280`, `MAX_MTU = 1500`; `pub fn first_error(&BridgeConfig) -> Option<String>`.

- [ ] **Step 1: Write failing tests** in `settings.rs` for each Dart behaviour: valid and invalid keys, CIDR addresses, `host:port` endpoints, MTU bounds, optional preshared key; `save_rejects_invalid_without_writing`; `home_wifi_defaults_only_when_absent`; `saving_config_keeps_home_wifi_and_vice_versa`; `an_empty_home_wifi_is_kept`; `reads_a_flutter_era_settings_json` (fixture with the exact keys the Dart `encodeBridgeConfig` writes) and `writes_the_same_keys`.
- [ ] **Step 2:** Run `cargo test --manifest-path rust/Cargo.toml -p cellbridge_core settings`. Expected: FAIL (module missing).
- [ ] **Step 3:** Implement from the Dart source, matching its messages and key names exactly (`privateKey`, `address`, `peerPublicKey`, `presharedKey`, `endpoint`, `mtu`, `homeWifiPatterns`).
- [ ] **Step 4:** Run the same test, then the workspace tests. Expected: PASS.
- [ ] **Step 5:** Commit, message `core: settings store and validation`.

### Task 3: Setup payload and formatting in the core

**Files:**
- Create: `rust/cellbridge_core/src/setup_payload.rs`, `rust/cellbridge_core/src/format.rs`
- Port from: `lib/src/setup_qr.dart`, `lib/src/format.dart`, `test/setup_qr_test.dart`, `test/format_test.dart`

**Interfaces:**
- Produces: `pub const SETUP_PREFIX: &str = "CELLBRIDGE1:"`; `pub struct SetupPayload` (the fields `parseSetupQr` returns, including `phone_public_key: Option<String>`); `pub fn parse(raw: &str) -> Result<SetupPayload, String>`; `pub fn to_config(&SetupPayload, private_key: &str) -> BridgeConfig`; `format::format_bytes(u64) -> String`, `format::format_mbps(u64) -> String`.

- [ ] **Step 1: Write failing tests** copying every case from the two Dart test files as Rust tests with their exact expected strings.
- [ ] **Step 2:** Run `cargo test -p cellbridge_core setup_payload format`. Expected: FAIL.
- [ ] **Step 3:** Implement from the Dart sources.
- [ ] **Step 4:** Run the same tests. Expected: PASS.
- [ ] **Step 5:** Commit, message `core: setup payload parsing and formatting`.

### Task 4: Linux bridge and Linux router-setup helpers in the core

**Files:**
- Create: `rust/cellbridge_core/src/linux_bridge.rs`
- Port from: `lib/src/linux_bridge.dart`, the Linux half of `lib/src/router_setup_api.dart`, `test/linux_bridge_test.dart`, `test/linux_router_setup_test.dart`

**Interfaces:**
- Produces: `pub trait Runner { fn run(&self, program: &str, args: &[&str]) -> Result<Output, String>; }` (real impl `SystemRunner`); `pub struct LinuxBridge { .. }` with `new(config_dir: PathBuf, status_path: PathBuf, unit: String, runner: Box<dyn Runner>)`, `start(&BridgeConfig) -> Result<(), String>` (writes `phone.conf` as the Dart does, creates `enabled`, `systemctl restart`), `stop() -> Result<(), String>` (removes `enabled`, `systemctl stop`), `refresh() -> (BridgeStatus, Stats)` reading `status_path` (default `/run/cellbridge/status.json`); `pub fn wifi_gateway(routes: &str) -> Option<String>`; `pub fn identity_path/host_pin` helpers matching where `LinuxRouterSetupApi` stores the phone identity and host pins under the config dir.

- [ ] **Step 1: Write failing tests** porting each Dart test (file contents written, `systemctl` verbs called, status JSON mapping including error reason, gateway pick from `ip route` text, identity and pin files).
- [ ] **Step 2:** Run `cargo test -p cellbridge_core linux_bridge`. Expected: FAIL.
- [ ] **Step 3:** Implement with a fake `Runner` in tests and real `std::process::Command` in `SystemRunner`.
- [ ] **Step 4:** Run the tests. Expected: PASS.
- [ ] **Step 5:** Commit, message `core: Linux bridge and Linux setup helpers`.

### Task 5: App crate, theme and component kit

**Files:**
- Create: `rust/cellbridge/Cargo.toml` (lib `cdylib` + `rlib`, bin `cellbridge`, deps as qlaunch/pige including `iced`, `iced_android`, `tokio`, `jni` on Android, `cellbridge_core`), `src/{lib.rs,main.rs,theme.rs}`, `src/components/{mod.rs,buttons.rs,fields.rs,forms.rs,chrome.rs,dialog.rs,spinner.rs}`
- Modify: `rust/Cargo.toml` (add member and the `[patch.crates-io] android-activity` entry, release `strip`)
- Adapt from: `/home/bronson/Projects/pige/rust/pige/src/theme.rs` and `components/`

**Interfaces:**
- Produces: `theme::Palette`, `theme::TextRole`; component builders generic over the message type `M: Clone + 'static`: `button(label, M)`, `button_maybe(label, Option<M>)`, `text_field(label, value, on_input)`, `password_field(...)`, `section_card(title, content)`, `setting(label, control)`, `app_bar(title, back: Option<M>, actions)`, `toast(&str)`, `dialog(title, body, actions)`, `spinner()`.

- [ ] **Step 1: Write failing tests** that each builder constructs without panicking for empty and long strings, and that `Palette` colours meet a minimum contrast for text on surface (copy pige's theme tests if present).
- [ ] **Step 2:** Run `cargo test -p cellbridge`. Expected: FAIL.
- [ ] **Step 3:** Adapt the theme and builders from pige, replacing its `Message` with a generic `M`.
- [ ] **Step 4:** Run `cargo test --workspace` and `cargo build -p cellbridge` on Linux. Expected: PASS, a window binary builds.
- [ ] **Step 5:** Commit, message `app: iced crate with theme and component kit`.

### Task 6: Platform trait, desktop platform, app shell and Home

**Files:**
- Create: `rust/cellbridge/src/{app.rs,message.rs,platform/mod.rs,platform/desktop.rs,screens/mod.rs,screens/home.rs,screens/get_started.rs}`, `test_support.rs` (a `FakePlatform`)

**Interfaces:**
- Produces: `pub trait Platform: Send + Sync + 'static` with: `load_config() -> Result<Option<BridgeConfig>, String>`, `save_config(&BridgeConfig)`, `home_wifi() -> Result<String, String>`, `save_home_wifi(&str)`, `wifi_permission() -> Option<String>` (`None` on desktop; `Some("ready")` or what is missing), `request_wifi_permission()`, `open_wifi_settings()`, `open_app_settings()`, `bridge_start(&BridgeConfig)`, `bridge_stop()`, `bridge_state() -> (BridgeStatus, Stats)`, `router_gateway() -> Option<String>`, `identity() -> Option<String>`, `save_identity(&str)`, `host_pin(endpoint) -> Option<String>`, `save_host_pin(endpoint, fingerprint)`, `router_setup_start(host, port, request_json) -> Result<(), String>`, `router_setup_snapshot() -> String`, `router_setup_cancel()`, `test_connection(&BridgeConfig) -> Result<(), String>`, `diagnostics_json() -> Option<String>`. `App::new(Arc<dyn Platform>)`, `Message`, `update(&mut App, Message) -> Task<Message>`, `view(&App) -> Element<Message>`.

- [ ] **Step 1: Write failing tests** on `update` with `FakePlatform`: starts on get-started when `load_config` is `None`; a saved config shows the unified card order (status, stats, connect); `Connect` calls `bridge_start` and a failure shows the plain error from `explain_bridge_error`, with the raw detail kept; an unknown or empty error still renders "Needs attention"; the label for `BridgeState::Error` is "Needs attention"; `OpenWifiSettings` appears only when the help's action is `openWifiSettings` and the platform can; polling updates stats; Connect is disabled while connecting.
- [ ] **Step 2:** Run `cargo test -p cellbridge app`. Expected: FAIL.
- [ ] **Step 3:** Implement the shell. `DesktopPlatform` wraps `SettingsStore<FileBackend>`, `LinuxBridge`, and the core router-setup functions; status polling is a 500 ms subscription active only while not idle.
- [ ] **Step 4:** Run the tests, then `cargo run -p cellbridge` on Linux and confirm Home renders. Expected: tests PASS, window opens.
- [ ] **Step 5:** Commit, message `app: shell, platform seam and home screen`.

### Task 7: Settings list, Home Wi-Fi and Advanced

**Files:**
- Create: `rust/cellbridge/src/screens/{settings.rs,home_wifi.rs,advanced.rs,diagnostics.rs}`
- Port from: `lib/src/settings_screen.dart`, `home_wifi_screen.dart`, `config_screen.dart`, `diagnostics_screen.dart` and their tests

**Interfaces:**
- Consumes: Task 2 validators and store, Task 3 `parse`/`to_config`, Task 6 `Platform`.
- Produces: screens reachable from `Message::OpenSettings` with rows Router, Home Wi-Fi, Advanced and Diagnostics (row only when `diagnostics_json()` is `Some`); Home Wi-Fi saves only the patterns, an empty value is valid, the permission block shows only when `wifi_permission()` is `Some`, with **Open app settings** when it is not `ready`; Advanced holds every config field, generate-key-pair, derived public key, test connection, and (Linux) paste setup; saving the config never touches the patterns.

- [ ] **Step 1: Write failing tests** on `update`: `saving_home_wifi_leaves_the_config_alone`, `an_empty_home_wifi_can_be_saved`, `permission_block_is_absent_on_desktop`, `advanced_rejects_invalid_fields_with_the_core_messages`, `generate_fills_private_and_public_keys`, `saving_config_leaves_the_patterns`, `paste_setup_fills_the_form_and_warns_on_a_different_phone_key`, `settings_list_hides_diagnostics_without_a_platform_report`.
- [ ] **Step 2:** Run `cargo test -p cellbridge screens`. Expected: FAIL.
- [ ] **Step 3:** Implement the screens with the Task 5 components; use `cellbridge_core::keys` for generate/derive.
- [ ] **Step 4:** Run the tests and click through the screens on Linux. Expected: PASS.
- [ ] **Step 5:** Commit, message `app: settings, home Wi-Fi and advanced screens`.

### Task 8: Router setup screen

**Files:**
- Create: `rust/cellbridge/src/screens/router_setup.rs`
- Port from: `lib/src/router_setup_screen.dart`, `test/router_setup_screen_test.dart`

**Interfaces:**
- Consumes: `Platform::router_*`, `identity`, `host_pin`, core `router_default_address`, `router_setup_data_use_mb`, snapshot JSON fields (`state`, `logs`, `fingerprint`, `phoneOptions`, `result`, `error`).
- Produces: `Message::OpenRouterSetup`, `Message::RouterSetup(..)`; stages `connecting`, `hostKey` (fingerprint confirm and pin save), `choosePhone` (options from the core, default selection, Add disabled when full), `checkingInternet`, `waitingForInternet`, `registering`, `success` (config saved via `save_config`, returns to Home with "Router set up"), `error`; data-use notice from the core; password never stored or shown after an error.

- [ ] **Step 1: Write failing tests** porting every case of `router_setup_screen_test.dart` as `update`/snapshot tests with a scripted `FakePlatform` snapshot (host-key pin flow, choose-phone defaults and full router, retry sends no choice, success saves and returns).
- [ ] **Step 2:** Run `cargo test -p cellbridge router_setup`. Expected: FAIL.
- [ ] **Step 3:** Implement; a subscription polls `router_setup_snapshot()` while a job runs.
- [ ] **Step 4:** Run the tests; on Linux, run the app against `standin_router` (existing bin) to drive a real setup. Expected: PASS and a completed setup.
- [ ] **Step 5:** Commit, message `app: router setup screen`.

### Task 9: Android shell and platform

**Files:**
- Create: `rust/cellbridge/src/platform/android.rs`, `scripts/build.sh`, `android/app/src/main/kotlin/dev/cellbridge/{MainActivity.kt,CellBridgeBridge.kt}`
- Modify: `android/app/build.gradle.kts`, `android/settings.gradle.kts`, `android/build.gradle.kts`, `AndroidManifest.xml`, `run_adb.sh`
- Delete: `BridgeChannel.kt`, `RouterSetupChannel.kt`, `ConfigStore.kt`'s channel glue (keep the store classes), the Flutter `MainActivity`, `GeneratedPluginRegistrant`
- Adapt from: `/home/bronson/Projects/qlaunch/android` and `scripts/build.sh`

**Interfaces:**
- Produces: `object CellBridgeBridge` with `@JvmStatic` methods mirroring `Platform` (`loadConfigJson(): String?`, `saveConfigJson(String)`, `homeWifi(): String`, `saveHomeWifi(String)`, `wifiPermissionStatus(): String`, `requestWifiPermission()`, `openWifiSettings()`, `openAppSettings()`, `startBridge()/stopBridge()/snapshotJson(): String`, `wifiGateway(): String?`, `identity()/saveIdentity`, `hostPin/saveHostPin`, `routerSetupStart(host, port, requestJson)` (opens the Wi-Fi-bound socket and calls `NativeBridge.routerSetup`, then binds the process to cellular while the job runs and releases on a terminal state, as `RouterSetupChannel` does today), `routerSetupCancel()`, `testConnection(configJson)`, `diagnosticsJson(): String`); `MainActivity : IcedActivity`; `AndroidPlatform` implementing `Platform` over JNI.

- [ ] **Step 1: Write failing tests**: Kotlin unit tests for the pure helpers moved out of the channel (`firstIpv4Gateway`, `isRunning`, router-setup input validation) running under `./gradlew :app:testDebugUnitTest`; Rust tests for `AndroidPlatform`'s JSON mapping using a fake JNI seam (`trait Jni`).
- [ ] **Step 2:** Run both. Expected: FAIL (missing).
- [ ] **Step 3:** Implement the bridge, platform and Gradle changes; remove the Flutter Gradle plugin and cargokit; add `android_main` to the app crate that calls `iced_android::init`, re-export `NativeBridge` JNI symbols so `BridgeService` still works headless; `scripts/build.sh` builds `libcellbridge.so` with the NDK and copies it to `jniLibs/arm64-v8a`.
- [ ] **Step 4:** Run `./gradlew :app:testDebugUnitTest`, `cargo test --workspace`, and `bash scripts/build.sh release`. Expected: PASS and an APK at `build/app/outputs/apk/release/app-release.apk`.
- [ ] **Step 5:** Commit, message `android: iced activity, Kotlin bridge and build script`.

### Task 10: Linux phone files and scripts

**Files:**
- Modify: `linux/system/*` (units, `.desktop`, Makefile, README) to run `cellbridge` instead of the Flutter bundle; `tool/phone-install*.sh`, `run_linux_phone.sh`, `run.sh`, `run_adb.sh`, `run_phone.sh`

- [ ] **Step 1:** List every reference to the Flutter bundle path and `flutter` in these files with `grep -n "flutter\|bundle" linux/system tool *.sh`.
- [ ] **Step 2:** Rewrite each to build with `cargo build --release -p cellbridge` and run `rust/target/release/cellbridge`; keep `run_adb.sh [release|debug] [--logs]` semantics, calling `scripts/build.sh`.
- [ ] **Step 3:** Run `bash -n` on each script and `./run.sh` (desktop window opens). Expected: syntax OK, app starts.
- [ ] **Step 4:** Commit, message `linux: system files and scripts run the iced binary`.

### Task 11: Remove Flutter completely

**Files:**
- Delete: `lib/`, `test/`, `pubspec.yaml`, `pubspec.lock`, `analysis_options.yaml`, `.metadata`, `.dart_tool`, `rust_builder/`, `linux/CMakeLists.txt`, `linux/runner/`, `linux/flutter/`, any `ios/` `macos/` `windows/` `web/` folders, `.fvmrc`, Flutter lines in `.gitignore`
- Modify: `README.md`, `docs/CONTEXT.md`, `docs/memory/*` (replace the Flutter wording; keep `core-decides-skin-renders.md` true for iced)

- [ ] **Step 1:** Confirm every Dart test file has a ported Rust test or a ledgered drop (list them in the commit message).
- [ ] **Step 2:** Delete the paths above with `git rm -r`.
- [ ] **Step 3:** Run `grep -rIl -i "flutter\|dart\b" --exclude-dir=.git --exclude-dir=target --exclude-dir=build --exclude-dir=superpowers .`. Expected: no output.
- [ ] **Step 4:** Run all gates from Global Constraints. Expected: PASS.
- [ ] **Step 5:** Commit, message `remove Flutter`.

### Task 12: Device check

- [ ] **Step 1:** With the Pixel 8 attached (confirm the printed model), `./run_adb.sh release`; the APK must install over the Flutter build without `adb uninstall`.
- [ ] **Step 2:** Walk through with the user: saved config and router identity are still there; permission prompt; Home card; **Settings**; router setup against the real router; error text; Connect.
- [ ] **Step 3:** Fix defects test-first, re-run the gates, and push `iced` (never `main`).
