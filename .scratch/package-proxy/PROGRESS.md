# Progress — package-proxy

## Project mechanics
Test: cd /home/bronson/Projects/cellbridge && python3 -I -m unittest discover -s router/tests -p test_install.py && cargo test --manifest-path rust/Cargo.toml && flutter test
Type-check: flutter analyze
Lint: none configured

## Slice 01 — core owns choice logic
- Built: `phone_choice` (options, default, full, limit, suggested priority), `remember_choice` (kept in the job, cleared on error/cancel), `default_router_address` (exposed as `router_default_address`); screen renders `phoneOptions` and sends the pick; gateway APIs pass the platform guess through the core.
- Files touched: rust/src/provisioning.rs, rust/src/api.rs, regenerated frb files, router_setup_api.dart, router_setup_screen.dart, RouterSetupChannel.kt (returns null when no gateway), tests.
- New exports/interfaces: Snapshot.phoneOptions {options[{choice,label,priority,handshakeAgeSeconds,suggestedPriority,enabled}],defaultChoice,full,limit}.
- Conventions confirmed: regenerate bindings with `flutter_rust_bridge_codegen generate` after changing api.rs.
- Surprises: none.
- Built by: inline.

## Slice 02 — proxy fetcher
- Built: `package_proxy.rs`: `PackageProxy::serve` (one HTTPS GET per connection, host allowlist, caps, 403/405/408/413/431/502), `Fetcher` trait, `HttpsFetcher` (ureq + rustls, no redirects off-list).
- Files touched: rust/Cargo.toml (ureq 3, rustls), rust/src/package_proxy.rs, rust/src/lib.rs.
- New exports/interfaces: `PackageProxy::new(hosts, per_request, total)`, `serve(stream, &fetcher)`, `HttpsFetcher::new(hosts)`.
- Surprises: the manual real-network test caught TooLarge mapped to Failed; fixed.
- Built by: inline.

## Slice 03 — tunnel and router
- Built: `feeds` and `CELLBRIDGE_PROXY` in the router scripts; `Uplink`, SSH reverse forward on 127.0.0.1:18000, tunnel handler in provisioning.rs; waits with a clear message when no mobile data or no feeds.
- Surprises: the fake router must serve the tunnel off its message loop.
- Built by: inline.

## Slice 04 — mobile data and notice
- Built: Android binds the process to cellular right before the job starts and releases on terminal snapshot, cancel, close; `router_setup_data_use_mb` from the core; notice on the setup screen; README.
- Built by: inline.
