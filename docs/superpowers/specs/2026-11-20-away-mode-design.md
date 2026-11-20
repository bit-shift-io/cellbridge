# Home Wi-Fi gating and battery use

## Intent and approved behavior

Keep CellBridge enabled for automatic home reconnection without running its
forwarding machinery on mobile-only or unrelated Wi-Fi connections. Normal
phone mobile data must remain usable throughout.

- Add “Home Wi-Fi names”: comma-separated, case-insensitive patterns.
- `spud*` matches names starting with `spud`; a pattern without `*` is an exact
  match. `*` matches zero or more characters; other characters are literal.
- Trim surrounding whitespace and ignore empty comma entries. An empty list
  permits no networks (never silently falls back to any Wi-Fi).
- Pre-fill missing settings with `spud*` for this requested trial.
- Matching permits an attempt, not authentication: WireGuard keys still verify
  the router.
- No Wi-Fi, a nonmatching name, or an unavailable name means no Rust bridge,
  no retained cellular request, no process binding, and no forwarding wake lock.
- Resume automatically when an eligible network becomes available.
- Explicit Disconnect disables recovery until the user enables it again.
- Explain missing permission or disabled Location instead of retrying blindly.
- Stop reposting unchanged notifications and unchanged Quick Settings tiles.
  Connected speed text may update at most once per second when it changes.
  User follow-up: show the faster current direction in the single-line title,
  e.g. `Connected: 10 Mb/s Down` or `Connected: 0.1 Mb/s Up`, with no connected
  subtitle. Ties show Down.

## Approaches

1. Notification deduplication and slower retries only: smallest patch, but keeps
   unnecessary network requests and attempts on unrelated Wi-Fi.
2. Home Wi-Fi gating plus request lifecycle and notification fixes: selected by
   the user, with SSID patterns to identify their `spud*` networks.

## Implementation choices

Use a separate Android preference record for home Wi-Fi patterns, exposed through
the settings channel. Do not put an Android-only field into the generated Rust
WireGuard configuration. Keep existing encrypted keys and setup/QR behavior intact.

Observe networks passively while waiting. Acquire the cellular keeper only after
finding eligible Wi-Fi; observe the resulting cellular availability before starting
Rust. Release native flows before unbinding or releasing cellular. Cache callback
network state rather than repeatedly enumerating every network while away.

Read SSID using platform APIs appropriate to the Android version, including
location-sensitive callback flags on API 31+. Add ACCESS_WIFI_STATE and the
location permissions actually required for SSID access. Request precise foreground
location from an activity with a clear Wi-Fi-name explanation; if background
location is necessary for screen-off/home-arrival operation, expose the separate
Android settings grant flow and explain why. Do not collect GPS coordinates,
start scans, or repeatedly prompt. Permission denial, Location changes and grants
must refresh eligibility without requiring an app restart.

Present waiting as enabled but not connected, with a reason visible in the
dashboard/diagnostics and notification. Keep the toggle stoppable and avoid
repeating identical diagnostic events.

## Scope and constraints

This trial addresses confirmed notification churn and unnecessary away networking.
No router changes, normal mobile-data settings changes, battery-stat resets, or
promised percentage saving. No change to the connected forwarding hot path or
Rust's retry algorithm in this patch. Failed attempts on matching home Wi-Fi can
be tuned separately after trial results.

## Verification

Automated tests cover pattern semantics, persistence, permission-denied/unknown
SSID, home/public/no-Wi-Fi transitions, cellular request cleanup, explicit stop,
and notification/tile deduplication. Test supported Android API branches.

Build a release APK. With permission, update the connected phone without clearing
app data; guide the user through required permissions and confirm saved patterns.
Leave battery history intact for the next-day real-world trial.
