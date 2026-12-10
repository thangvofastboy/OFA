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
- `src/agent_favorites.rs` from
  `crates/sheprd-remote-control/src/control/favorites.rs` (commit `32e4e6c88`)
  and `crates/sheprd-gpui/src/agent_favorites.rs` (commit `a70f7ee01`):
  favorite agents, bounded per host and dropped on a new daemon boot. One JSON
  file on this computer keyed by host instead of each host's daemon; herdr-core
  and named-session panes dropped.
- `src/agent_favorites/tests.rs` from
  `crates/sheprd-remote-control/src/control/favorites/tests.rs`: the same cases,
  plus the store's file, host keys and host bound.
- `src/sidebar/favorites.rs` from `crates/sheprd-gpui/src/sidebar/agents/favorites.rs`
  and the favorites marks of `crates/sheprd-gpui/src/sidebar/render/agent_rows.rs`
  (commit `a70f7ee01`): the Favorites heading, the rule under it and the star.
  Favorites are lifted above the user's groups; the row's text yields to the star.
- `src/sidebar/layout_tests/favorite_agents.rs` from
  `crates/sheprd-gpui/src/sidebar/layout_tests/favorite_agents.rs`: one host,
  starred through the window, with the numbered order checked against the paint.
- `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/Favorites.kt`
  (at the repository root) from
  `android/core-model/src/main/kotlin/org/sheprd/model/PendingFavorites.kt`
  (commit `f651f3270`): stars shown at once and kept over answers until OFA's
  agent list confirms them. Keyed by pane id only, one coalescing write per pane.
- `src/worktree_scripts/include.rs` from
  `crates/sheprd-gpui/src/worktree_scripts/include.rs` (commit `3689ee169`):
  the ignored files `.worktreeinclude` names, copied from the main checkout
  into a new worktree before its setup reads `.herdr/worktree.toml`. No cloud
  or demo host; SSH has one script lane.
- `src/worktree_scripts/include/tests.rs` and
  `src/worktree_scripts/tests/include.rs` from the same paths under
  `crates/sheprd-gpui/src/worktree_scripts/`: the same cases against
  `herdr_client` and OFA's window.
- `src/repo_items/bases.rs` and `src/repo_items/bases/tests.rs` from
  `crates/sheprd-gpui/src/repo_items/bases.rs` and its `bases/tests.rs`
  (commit `3b393cc3b`): local branches with their full commit, `HEAD` marked,
  read with one bounded Git call; newest first and capped, no remote host.
- `src/menu/worktree_base.rs` from `crates/sheprd-gpui/src/menu/worktree_base.rs`
  (commits `3b393cc3b`, `52129380b`): the new worktree form's base, sent as
  the full commit shown. An inline searchable list instead of a dropdown;
  `HEAD` keeps the ref the form sent before; no command preselects a branch.
- `src/menu/workspace/creations.rs` from
  `crates/sheprd-gpui/src/menu/workspace/creations.rs` and `creations/answer.rs`
  (commits `992d3adf7`, `ce1ca21e7`, `c88c7c17d`): typed New worktree requests
  sent with Herdr's focus left alone, one per device in their own answer slot,
  followed only from the tab and pane they were asked from. One create step
  read from the asking connection's mailbox; no reuse, landing, command line
  or progress mark.
- `src/sidebar/creation_row.rs` from
  `crates/sheprd-gpui/src/menu/workspace/creations/row.rs`: the line under the
  asking workspace with branch, elapsed seconds and Retry/Dismiss on a refusal.
  Text only, no busy bar.
- `src/menu/worktree_tests/background_create.rs` from
  `crates/sheprd-gpui/src/menu/workspace/creations/tests.rs`: the same rules
  against OFA's fixture daemon.
- `src/agent_prompt.rs` from `crates/sheprd-client/src/herdr/prompt.rs` and
  `crates/sheprd-remote-control/src/web/prompt.rs` (commit `8f833ae4f`): the
  numbered menu a terminal agent waits on, read from its screen, and the plan
  that answers it only when the question shown is still on screen. Keys are
  Herdr key codes sent as pane input; typed words must be one line; the pane's
  text comes from the cells the window holds.
- `src/agent_prompt/tests.rs` from `crates/sheprd-client/src/herdr/prompt/tests.rs`
  and `crates/sheprd-remote-control/src/web/tests/prompt.rs`: the same cases,
  plus marker-less lists, two markers, wrapped details, bounds and one-line words.
- `src/remote/api/prompt.rs` from `crates/sheprd-remote-control/src/web/prompt.rs`:
  `GET`/`POST /api/agents/<pane>/prompt`, behind the terminal gate, read and
  answered on the UI thread through the window's connection, focused pane only.
- `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/QuestionSheet.kt`
  (at the repository root) from the phone contract of
  `crates/sheprd-remote-control/src/web/prompt.rs`: the question card above the
  input; an OFA without the route keeps the number chips.
- `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/AgentFilter.kt`
  (at the repository root), with the phone's agent list filter (commit
  `6c1f4fcf6`) and unread count (commit `5325d20b3`) as UI references only:
  filter and sort chips and the count of finished agents, which is Herdr's
  `done` status rather than a per-phone read ledger.
- `src/mcp.rs` and `src/mcp/{jsonrpc,line,server,session,tool,error}.rs` from
  `crates/sheprd-mcp/src/` (commit `4c34f1371`): the runtime-free MCP server
  over stdio (newline-delimited JSON-RPC 2.0, bounded messages, one call at a
  time, `ping` during a call, cancellation), as a module of `ofa` instead of
  a crate, with the `sheprd-gpui/src/mcp.rs` handler and the two error enums
  merged.
- `src/mcp/{arguments,setup,tools}.rs` and `src/mcp/tools/{read,act}.rs` from
  `crates/sheprd-gpui/src/mcp/`: the shape (a `Spec` table where each tool
  builds a typed `ControlCommand`, closed schemas, hints, `mcp config`
  snippets); the tool table is rewritten for OFA's commands.
- `src/mcp/tests.rs` and `src/mcp/tests/*.rs` from `crates/sheprd-mcp/src/tests/`
  and `crates/sheprd-gpui/src/mcp/tests/`: the same cases, plus a check that
  every tool builds the command its `ofa` spelling does.
- `src/control/protocol/relay.rs` from `crates/sheprd-control-protocol/src/protocol.rs`
  (`Via`, `Request::via`): only the MCP relay. `src/control/server/relay.rs` from
  `crates/sheprd-gpui/src/control/server/relay.rs`: the refusal while
  `[features] mcp` is off and the flash naming the client.
- `src/github/check_log.rs` and `src/github/check_log/tests.rs` from
  `crates/sheprd-github/src/check_log.rs` (3e97c303f): the job-log fetch that
  follows GitHub's redirect without the token, the bounded tail, and the
  excerpt that ends at the last `##[error]` line.
- `src/remote/api/pr_log.rs` from
  `crates/sheprd-remote-control/src/web/github.rs`: the log route's refusals
  and one read at a time.
- `src/remote/watchdog.rs` and `src/remote/tests/watchdog.rs` from
  `crates/sheprd-gpui/src/remote/supervisor/heal.rs` and `tests/heal.rs`
  (4e6c071b9, 874cbabe7): the probe, miss count, backoff and give-up.
- `android/.../remote/PrMerge.kt` takes its shape (readiness, method, a
  confirm naming PR, method and head) from the iOS merge card (b0f995814).
- `src/lessons/safety.rs` from `crates/sheprd-memory/src/safety.rs`: what a lesson may not hold (hidden
  characters, prompt markup, instruction overrides, secrets), with OFA's
  `UNTRUSTED` fence markers in place of Sheprd's tags.
- `src/lessons/kind.rs` from `crates/sheprd-memory/src/model.rs`: the entry
  kinds, stored in OFA's lessons file.
- `src/security.rs`, `src/security/model.rs` and `src/security/fetch.rs` from
  `crates/sheprd-gpui/src/security.rs`, `security/model.rs` and
  `security/fetch.rs`: the Dependabot alert model, `Severity`, `valid_name`,
  the GHSA check, the GraphQL query and its parse, and the REST check of an
  empty listing, read for the orchestrator's sources without private reports.
- `src/control/server/security.rs` from
  `crates/sheprd-gpui/src/control/server/hosts/security.rs`: the answer's alert
  cap and byte budget.
- `src/claude_session/activity.rs` and `src/window/claude_drawer/activity.rs`
  from `crates/sheprd-gpui/src/chat/view/rail.rs` and
  `chat/view/rail/activity.rs`: the rail's sections (plan, sub-agents,
  shells, changed files), what runs first in start order and what ended most
  recent first, and the row cap with the rest counted, built from Claude
  Code's transcript instead of ACP activity events.
- `src/pull_request/stack.rs` from `crates/sheprd-github/src/pull_request/stack.rs`:
  the stack model (`Stack`, `Layer`, `Blocker`, `Verdict`), the lowest
  blocker, what a merge at a layer lands, and the merge queue entry, read
  leniently and asked for only once GitHub's schema has stacks.
- `src/pr_actions/queue.rs`, `src/menu/pr_queue.rs` and the `pr merge` and
  `pr queue` handlers in `src/control/server/hosts/pr.rs` from
  `crates/sheprd-gpui/src/menu/pr_queue.rs` and
  `crates/sheprd-gpui/src/control/server/hosts/pr.rs`: the commands that only
  open the Git popup's dialog, their refusals, Enter not confirming a dialog
  a command opened, and the queue confirmation, adding through GraphQL
  `enqueuePullRequest` instead of upstream's REST landing.
