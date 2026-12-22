Status: scoped 2026-12-22 from a read-only diagnosis (nothing measured)
Path: full (both phone and computer, wire contract)

# Phone: connection drops and terminal lag

User complaint: "hay rớt kết nối, terminal trễ".

## In scope (fix)

1. Lag: one sent line = several POSTs, each `Connection: close` (Api.kt:918, typing() Api.kt:997,
   Terminal.kt:274-292, Outbox.kt:294-300; server one input per POST, crates/ofa/src/remote/…/terminal.rs:226
   parse_input). Fix: `/api/terminal/input` also accepts `{"inputs":[...]}` applied in order, all or
   nothing (validate all first, bounded count/size). Phone sends one POST per line. Keep
   `Connection: close` (NotSent no-double-typing guarantee, Api.kt:891-905). Compatibility: a phone
   talking to an older computer that refuses the batch shape (400/404/unknown-field code) falls back to
   per-input POSTs; remember the fallback per Api instance. Older phones keep working (single shape stays).
2. Lag: echo waits for the 80 ms LIVE tick (stream.rs:45); the 16 ms fast tick for 2 s is stamped only
   after scroll (stream.rs:21-22, 213-218; api/pane.rs:297). Fix: stamp it on terminal input/click too.
5. False "not answering": one `Live.Unavailable` sets the banner at once (Home.kt:419). Fix: show it only
   if no good event arrives within ~2 s after it.
6. Any ApiError on the feed shows the banner at once (Home.kt:431-432). Fix: 5xx counts like an
   IOException (failures counter + sseReconnectDelayMs). 401/404 unchanged.
7. Dead feed detected late: STREAM_READ_MS=35 s (Api.kt:205), heartbeat is 10 s (stream.rs:47).
   Fix: 25 s; fix the stale "15 s" comment (Api.kt:204).
8. NetworkWatch reacts only to onAvailable; `lostSinceAvailable` never read (NetworkWatch.kt:44,51,56).
   Fix: reconnect after onLost→onAvailable and on onLinkPropertiesChanged of the default network; do not
   restart a healthy feed on a bare onAvailable that had no loss.
9. Clean feed end (600 s lifetime) waits RECONNECT_MS=1 s (Home.kt:292) though the comment says "at
   once" (Home.kt:438). Fix: 0 ms after a clean end.

## Out of scope (needs measurement or user decision)

- #3 full-screen uncompressed frames and send-buffer backlog; #4 slow parts inline on the feed thread;
  #10 zombie feeds without SO_KEEPALIVE; running the feed in STARTED instead of RESUMED (behaviour change).

## Tests

- Rust: batch input parse/validate (order, all-or-nothing, bounds, malformed), fast-tick stamp on input.
  New topic test files under the module's tests/ dir. Gates: `just format`, `just ci`.
- Kotlin: batching of typing() into one request body, fallback decision, banner debounce and 5xx
  classification as pure functions; `./gradlew testDebugUnitTest`.
- docs/cli.md / remote API docs if the input endpoint is documented there.
