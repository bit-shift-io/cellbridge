### Q1: Automatic or asked?
**Decision:** Automatic fallback, with the data estimate stated on the setup screen.
- **Why:** Fewer taps; the user accepts a few MB.
- **Alternatives considered:** One-tap consent — rejected by the user.

### Q2: Which platforms?
**Decision:** Android and Linux, one shared Rust proxy.
- **Why:** The bridge already binds the whole process to cellular; SSH uses a socket pre-bound to Wi-Fi, so new Rust sockets leave over mobile data.
- **Implication:** Adds a TLS client (rustls, bundled roots) to the core.
- **Alternatives considered:** Kotlin proxy for Android, none for Linux — rejected, two implementations.

### Q3: Proxy protocol
**Decision:** Forward-fetch proxy: `GET <https url>` in, the phone fetches and relays.
- **Why:** Verified on the router: `uclient-fetch` sends the full URL to the proxy; it does not use CONNECT.
- **Implication:** `opkg` still checks signatures, so the proxy needs no trust.

### Q4: Core versus skin
**Decision:** Decisions move into Rust: option list, suggested priority, default choice, full-router rule, choice memory, default address.
- **Why:** The GUI is a replaceable skin; Dart logic would be rewritten per skin.

## Assumptions
- Worst-case download is about 2.2 MB (0.85 MB indexes, 1.35 MB packages); the notice says up to about 3 MB.
- No mobile data means no proxy; setup fails with a clear message rather than waiting.
