# Move CellBridge's UI from Flutter to iced

Status: draft for approval. Date: 2026-12-30. Branch: `iced` (Flutter `main` stays untouched until the switch).

## Intent and why

Flutter builds are painful (SDK, GTK dev packages, a stale-cache failure this week) and the app feels slower than the iced apps (pige, qlaunch). The Rust core already owns every decision (docs/memory/core-decides-skin-renders.md), so the UI is a replaceable skin. Replace the Flutter skin with an iced one, built on a component kit that CellBridge owns internally, the way pige and qlaunch each own theirs.

## Goals

- Feature parity with the Flutter app as it stands on `main`:
  - Home: unified status/statistics/Connect card; plain-words errors with **Open Wi-Fi settings**; get-started view when nothing is saved.
  - Router setup over Wi-Fi, all stages: host-key confirmation, login, add-or-replace phone choice, data-use notice, waiting-for-internet, success.
  - Settings list: Router, Home Wi-Fi (names and permission on one page), Advanced (keys, address, peer, preshared key, endpoint, MTU, test connection, paste setup on Linux), Diagnostics (Android).
- Android and Linux both run the iced app from one codebase.
- Same Android package id (`dev.cellbridge.cellbridge`) and signing key, so the new APK installs over the Flutter one and keeps the saved identity.
- A `components/` kit and `theme` module inside the app crate (Material-3 style, adapted from pige's), so screens only compose builders.
- Builds with `./run_adb.sh` and `./run.sh` and no Flutter or Dart tooling.

## Non-goals

- Camera QR scan, password autofill and TalkBack support (dropped on purpose; paste setup remains).
- A shared crate across cellbridge, pige and qlaunch.
- Any change to router scripts, the provisioning protocol, WireGuard handling or the package proxy.
- New features. This is a like-for-like port.

## Anti-goals

- Breaking the headless Android service (`BridgeService`, tile, boot receiver) that works without any UI.
- Losing the Linux phone path (`linux/` kernel bridge, `bridge_launcher`).
- A rewrite that is only checked at the end; each screen is verified on Linux desktop as it lands.

## Constraints

- iced and android-activity pinned exactly as qlaunch and pige do (`iced_android-v0.1.1` forks); Android NDK `28.2.13676358`; arm64 only; JDK 17-25.
- Rust core decides; the iced `update`/`view` render state and send messages. State and choices that today live in Dart move into the core or the app's own `update`, with unit tests on `update`.
- Android OS access goes through one Kotlin object with `@JvmStatic` methods called over JNI (qlaunch's `QLaunchBridge` pattern). The current `BridgeChannel`, `RouterSetupChannel` and settings channel classes are replaced by it; `NativeBridge`, `BridgeService`, `WifiAccess`, `NetworkBinder` and friends stay.
- Existing router-side tests, core tests and sandbox suites must still pass.

## Approaches considered

- **A. Staged migration with Flutter kept to parity.** Safer, but slower; the user already has a working copy on `main`.
- **B. One-pass rewrite on a new branch (chosen).** Faster to finish. The risk of "nothing runs until late" is covered by the user's working `main` and by the Linux desktop target, where each screen can be run as it is built.

User picked B on 2026-12-30: the working app on `main` is the safety net.

## Design

**Workspace.** `rust/` becomes a Cargo workspace like qlaunch's: `cellbridge_core` (everything in `rust/src` today minus the Flutter bridge: `api.rs`, `frb_generated.rs`, FRB dependency; keeps the bins and integration tests) and `cellbridge` (iced app, `cdylib` + `rlib` + desktop bin, `android_main`). The Flutter tree (`lib/`, `pubspec.yaml`, `linux/`, `rust_builder/`, `test/`) is deleted on this branch once its behaviour is ported; it remains on `main`.

**App shape.** `App` state + `Message` + `update` + `view`, screens under `screens/`, components under `components/`, theme under `theme.rs`. Screens: `home`, `get_started`, `settings`, `home_wifi`, `advanced`, `router_setup`, `diagnostics`. Long operations (router setup job, bridge start/stop, polling status) run as iced `Task`s and subscriptions that call the core.

**Platform seam.** A `Platform` trait in the app crate with two implementations: `android` (JNI to `CellBridgeBridge.kt`) and `desktop` (file-backed settings, the Linux bridge, `ip route` gateway lookup as the Linux code does today). It covers settings storage, home Wi-Fi permission status/request, open Wi-Fi and app settings, Wi-Fi gateway and socket preparation for router setup, bridge start/stop/snapshot, and diagnostics.

**Android shell.** `MainActivity : IcedActivity` replaces the Flutter `MainActivity`; the manifest keeps the existing service, tile, boot receiver and permissions. Gradle builds Kotlin only; `scripts/build.sh` builds the `.so` with the NDK and copies it to `jniLibs`, as qlaunch does.

**Parity checks.** Each screen's logic (choices, defaults, error wording) is already in the core; its iced `update` gets unit tests. On Linux the app is run and driven by hand per screen; on the Pixel, the final pass covers permissions, setup against the router, connect, and error text.

**Cut-over (later, with the user's go-ahead).** Rename `main` to `flutter`, make `iced` the new `main`, and push. Not part of the build work.

## Left to the builder

Exact component API and look (adapt pige's `components/` and `theme.rs`), message and screen naming, how the status/stat polling is scheduled, the Kotlin bridge's method names, the router-setup socket handoff between Kotlin and Rust, and the order of screens within the one pass.

## Calls made while writing this (builder's check; the user can overrule)

1. **`linux/`:** only the Flutter runner (`CMakeLists.txt`, `runner/`, `flutter/`) is deleted. `linux/system/` (systemd units, udev rules, `.desktop`, `cellbridge-linux`, Makefile) stays and is rewritten to run the iced binary instead of the Flutter bundle.
2. **Linux phone build and display.** `run_linux_phone.sh` and `tool/phone-install*.sh` are rewritten to build with plain `cargo`. The iced app enables both `wayland` and `x11` and the software renderer as a fallback, so it runs without a GPU stack. Whether it is smooth on the phone's real compositor is a Linux-phone acceptance check, not a design question. Logs go to stderr (journald under systemd); `./run.sh` and `./run_adb.sh --logs` keep their meaning.
3. **Linux bridge logic** (`linux_bridge.dart`, 204 lines of `systemctl`/`wg`/state-file handling) is ported to Rust in the `desktop` Platform with the same behaviour. The Dart tests for it and for the Linux router setup are the parity oracle and are ported as Rust tests.
4. **Dart logic moves to Rust.** Not everything is already in the core: settings validation/serialisation (`settings_store.dart`), setup-payload parsing (`setup_qr.dart`), byte/speed formatting (`format.dart`), status presentation and the screens' state handling are ported, each with its Dart test moved to a Rust test. The plan's size reflects that.
5. **Android saved settings:** the iced app uses the same `EncryptedSharedPreferences` store and keys through the Kotlin bridge, so no migration. Dart persists nothing of its own on Android (no `shared_preferences`). On Linux the file is `settings.json` in the app support directory (`~/.local/share/<app id>/`), so the desktop `Platform` reads and writes the same path.
6. **Native library:** the cdylib keeps the name `libcellbridge.so`, built by the `cellbridge` app crate, which links `cellbridge_core` as an rlib. The existing JNI symbols (`NativeBridge`) are re-exported from the app crate so the headless service keeps working from the same single library.
7. **Android build.** The Flutter Gradle plugin and cargokit are removed from the Gradle project; the shared signing key already committed at `android/keystore/` (see `android/keystore.properties`) is reused unchanged. `scripts/build.sh` follows qlaunch's.
8. **Permission results.** The Wi-Fi permission flow keeps its current approach of polling the permission status after the request (already done in `ensureWifiAccess`); no new activity-result hook is needed.
9. **Verification gates.** The existing suites stay hard gates: `router/tests` (python), the Rust unit and integration tests, and the Kotlin unit tests. Flutter's `test/` is deleted on this branch once each test is ported or dropped on purpose.
10. **Flutter `test/`:** every Dart test either becomes an `update`/core unit test or is dropped deliberately (camera QR and widget-only layout tests).
