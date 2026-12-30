# Simpler interface: router setup first, advanced hidden

Status: draft for approval. Date: 2026-12-30.

## Intent and why

Most people will use CellBridge by tapping **Set up router over Wi-Fi** once and then connecting. Today the app sends them to one long "Configuration" page that mixes Wi-Fi names, location permission, router setup, QR scan, raw WireGuard fields (private key, address, peer key, preshared key, endpoint, MTU) and a test button. After router setup the saved values only appear if the page is reopened, so it looks as though nothing happened. The status line says "Error" with no cause. The aim is a front door that matches the main path, with the technical detail kept out of the way.

## Goals

- First launch (nothing configured): the home screen offers one clear **Set up router** action.
- Router setup asks for the Wi-Fi permission as its own first step, then runs the existing flow, and on success returns to the home screen showing "Router set up".
- Settings is a short list: **Router**, **Home Wi-Fi**, **Advanced**. Home Wi-Fi names and the permission button live together on one page.
- **Advanced** holds everything technical: the existing `ConfigScreen` fields (unchanged), scan or paste router QR, test connection, and Diagnostics. The Diagnostics icon leaves the app bar.
- Bridge errors show a plain sentence with a fix, and the technical reason below it. The wording is decided in the Rust core or the platform layer; the Dart screen only renders it.

- The connected home screen is one unified card, top to bottom: the status (for example Connected), then the statistics, then the Connect/Disconnect button under them. The error message, when there is one, sits inside the same card under the status.

## Non-goals

- No step-by-step wizard covering every setting.
- No change to router setup behaviour, the WireGuard config format, key handling or saving.
- No new statistics or counters; the existing ones are only regrouped.

## Anti-goals

- Hiding Advanced so deeply that a user with a QR-only setup (no Wi-Fi flow, e.g. Linux paste) cannot reach it.
- Any regression in the key-handling code in `ConfigScreen`.

## Constraints

- Rust core owns decisions and defaults; Dart is a replaceable skin (docs/memory/core-decides-skin-renders.md). Error wording therefore comes from the core, not from Dart `if`s.
- Android and Linux share the screens; Linux has no location permission and uses paste instead of camera QR.
- `test/config_screen_test.dart` (1100 lines) keys off `ConfigScreen` fields; the approach keeps them valid.

## Approaches considered

1. Rebuild `Dashboard` and `ConfigScreen` in place. Least new code, but churns most tests and risks the key logic.
2. **Chosen:** add a thin layer and keep `ConfigScreen` as the Advanced page. New pieces only; existing logic and tests mostly stay.
3. A guided wizard for everything. Simplest for first run, most to build, poor for later edits.

Picked 2 by the user on 2026-12-30: it matches "setup router is the main interface, advanced hidden" with the least risk.

## Design

**Home screen.** Not configured: a prominent **Set up router** button and one line of explanation. Configured: one unified card holding the status, then the counters, then the Connect/Disconnect button below them (today the status, button and counters are separate blocks), plus a one-line summary (router/Wi-Fi) under the card. App bar has one **Settings** icon (Diagnostics icon removed).

**Setup flow.** Tapping **Set up router** first checks the location/Wi-Fi permissions (Android); if missing it explains in one sentence why and requests them, then opens the existing `RouterSetupScreen`. On success the saved configuration is applied to the home screen immediately (the screen already returns the config; the home state is updated and a "Router set up" message shown).

**Settings list.**
- Router: status (set up or not), add/replace phone (re-runs setup).
- Home Wi-Fi: names field (existing `_homeWifi` logic) plus permission explanation and button, one page, own Save.
- Advanced: the existing `ConfigScreen` with its Wi-Fi block removed; Diagnostics link; scan/paste QR; test connection.

**Errors.** The bridge status error becomes a short message plus a fix, chosen by cause: no Wi-Fi link, wrong Wi-Fi name, hotspot on, handshake timeout, no mobile data. The core maps the cause to a headline, a fix and the raw detail; the Dashboard shows headline and fix and puts detail below, and the state label becomes "Needs attention" rather than "Error". Where an obvious action exists (open Wi-Fi settings) a button is offered.

## Left to the builder

Exact copy, icons and spacing; whether the permission prompt is a dialog or an inline step; how the error cause is passed (extra field on `BridgeStatus` is the likely route); test updates to follow moved widgets.

## Calls made while writing this (builder's check; the user can overrule)

1. **Error causes: classify, don't add probes.** The core (Rust) maps the error and status text it already receives to a headline, a fix and the raw detail. Android already reports "Waiting for home Wi-Fi" and the core already reports handshake timeouts; those, plus "no configuration", get plain wording. No new Kotlin or Linux probes for hotspot or mobile data. Anything unrecognised shows "Needs attention" with the raw detail. Add probes later if real failures show a need. `BridgeStatus` gains optional `headline`, `fix` and `action` fields; FRB bindings are regenerated.
2. **Home Wi-Fi saving.** The new Home Wi-Fi page reads and writes the patterns through `SettingsStore` on its own Save. `ConfigScreen` stops showing the field and its save no longer touches the patterns, so the two pages never race. The Wi-Fi tests in `config_screen_test.dart` move to a new test file for the page.
3. **"Not configured" means no saved WireGuard config**, however it got there (Wi-Fi flow, QR or paste). Linux first launch shows **Set up router** and **Paste setup**; Android shows **Set up router** and **Scan QR** under it.
4. **"Router set up" is derived from a saved config; no new marker.** The one-line summary shows the saved home Wi-Fi names and the endpoint host.
5. **Permission denied.** Setup stops with one explanation and an **Open app settings** button; it does not continue degraded. Permanently denied uses the same button. (A small new platform call to open app settings.)
6. **Action buttons.** Only **Open Wi-Fi settings**, Android only, for the Wi-Fi-related errors. Linux shows text only.
