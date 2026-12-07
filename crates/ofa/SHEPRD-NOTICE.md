# Sheprd Attribution

Parts of this crate are adapted from Sheprd (https://github.com/sheprd-labs/sheprd),
licensed under Apache-2.0, at revision `3689ee169e86`. Each adapted file starts
with a comment naming its upstream path and what changed.

## Sheprd NOTICE

Apache-2.0 section 4(d) carries the attribution notices of Sheprd's root
`NOTICE` that pertain to the adapted files. They read:

```text
Sheprd
Copyright 2026 Fabien Penso

This product includes software developed as part of the Sheprd project (formerly Herdr UI),
licensed under the Apache License, Version 2.0. The full license text is in
LICENSE at the root of this repository.
```

## Adapted files

- `src/chat/drafts.rs` from `crates/sheprd-gpui/src/chat/drafts.rs` (commits
  `6a2591664`, `97eba06b8`): unsent chat drafts kept across restarts. Keyed by
  endpoint, pane and Claude Code session instead of pane and chat endpoint;
  herdr-core places dropped; synced by the window tick.
- `src/chat/drafts/tests.rs` from `crates/sheprd-gpui/src/chat/drafts/tests.rs`:
  the same cases for the new key, plus empty-field and oversized-file cases.
- `src/sidebar/draft_mark.rs` from `crates/sheprd-gpui/src/sidebar/agents/drafted.rs`:
  the pencil on a drafted agent's row. The text yields through a narrower row
  width instead of a per-layout reserve; no unread-dot offset.
- `src/sidebar/layout_tests/draft_marks.rs` from
  `crates/sheprd-gpui/src/sidebar/layout_tests/drafted_agents.rs`: one test for
  the pencil and the text clearing it.
