### Q1: When does the phone list appear?
**Decision:** Always, after SSH login, before registering.
- **Why:** The reinstall case causes no failure, so a conflict-only list never fires.
- **Implication:** New app stage between login and register.
- **Alternatives considered:** Conflict-only list — stale entries would still pile up.

### Q2: What does Replace keep?
**Decision:** Reuse the slot; pre-fill the old priority, user may change it.
- **Why:** One-for-one swaps would otherwise fail on "priority already used".
- **Implication:** Setup needs a replace path that rewrites the peer on an existing `wgN`.

### Q3: Backup over an existing install
**Decision:** Strip CellBridge-owned entries from the saved copy, log it, proceed.
- **Why:** Worst case the user runs setup again; refusing strands app-only users.
- **Implication:** Unmarked changes (dnsmasq upstream) may persist after revert.
- **Alternatives considered:** Refuse with an error — rejected, strands app-only users.

### Q4: Login defaults
**Decision:** Gateway first, `192.168.1.1` fallback; username `root` kept; password empty with autofill hints.
- **Why:** GL.iNet has no default root password; a guess fails and puts a credential in the UI.
- **Implication:** `_clearLogin` clears the password only; gateway skips `0.0.0.0` hops.

## Assumptions
- Android `RouteInfo.gateway` returns `0.0.0.0` for on-link routes (unverified on device).
