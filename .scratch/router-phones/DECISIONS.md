### Q1: Repair vs hand-fix
**Decision:** The script offers Repair for stale slots; the app never runs raw `uci`.
- **Why:** Same safety checks and tests as setup.
- **Alternatives considered:** App-side `uci delete` over SSH — rejected, a bug could remove a live phone.

### Q2: Names
**Decision:** Reuse the inventory's existing label field; the app sends the device model.
- **Why:** The script and list already carry it.

### Q3: Phones screen login
**Decision:** The screen asks for the router login each visit.
- **Why:** The password is never saved (promised on the setup screen).

### Q4: Duplicate priorities
**Decision:** The core rejects duplicates in the Phones screen.
- **Why:** Ties are otherwise broken silently by slot order.
