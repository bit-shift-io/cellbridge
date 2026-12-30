---
name: core-decides-skin-renders
description: Decisions and state machines live in the Rust core; the Flutter GUI is a replaceable skin that only renders snapshots and sends choices.
metadata:
  type: convention
---

**Why:** Logic in the Dart screen has to be rewritten for every other skin and is not covered by the core's tests.
**How to apply:** Any time a screen needs to decide something (what to offer, what is allowed, what to remember across a retry, what a default is), put it in `rust/` and expose it through the snapshot or an API function.

The core returns ready-to-render data (options, suggested values, enabled flags, notices). The skin owns presentation only: wording, layout, formatting an age as text. Android-specific plumbing (gateway lookup, binding a network) stays in Kotlin.
