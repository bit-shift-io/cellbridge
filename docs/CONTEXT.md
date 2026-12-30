# Glossary

- **Phone** — one registered WireGuard peer on the router (`wgN`).
  Not the app install; a reinstall is a new phone until replaced.
- **Slot** — a phone's interface, port and subnet (`wgN`). Replace reuses it.
- **Replace** — register a new phone key into an existing slot, dropping the old key.
- **Baseline** — the backup `revert` restores. It must not contain CellBridge-owned entries.
- **Core** — the Rust library. Owns decisions, state machines and all router setup logic.
  Not the GUI.
- **Skin** — a replaceable GUI over the core. Renders snapshots and sends choices; decides nothing.
- **Package proxy** — a loopback HTTP proxy the core runs during setup. It reaches the router over
  an SSH reverse tunnel and fetches the router's package files over the phone's internet.
  Not a general proxy: HTTPS `GET` to the router's own feed hosts only.
