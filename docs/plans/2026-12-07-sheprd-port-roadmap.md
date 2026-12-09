# Sheprd port roadmap: ten phases for OFA

Status: plan reviewed 2026-12-07 (advisor round 1 fixes applied)
Path: full (every phase writes user data, opens routes on the phone server, or adds control commands)
Inputs: `docs/plans/2026-12-07-sheprd-feature-gap.md` ("Recommended top 10"); upstream Sheprd
`3689ee169e86` (2026-12-07, Apache-2.0) read from `git log --grep` on its HEAD; OFA at branch
`fix/chat-return-button` (`559b3d1a`). Line counts below were taken with `wc -l` on that tree.

Nothing here is code. Each phase is mergeable alone: builds, tests and `just ci` stay green, and an
older phone or older `ofa` binary keeps working against a newer app.

## How to read this

Legend for the task tables.

| Diff | Worker | Reviewer |
| --- | --- | --- |
| lookup | haiku, low | none |
| pattern (code from an existing pattern, tests, docs) | sonnet, medium | opus, medium |
| logic (new logic, several files, hard debugging) | opus, medium | opus, high |
| critical (any Crit = Y, whatever the difficulty) | opus, high | opus, high + advisor |

- Crit = Y when the task touches user data on disk, system permissions, network or shell, a background
  process or IPC (control socket, phone HTTP server), or code with many shared callers.
- Par: tasks with the same letter share no files and may run in parallel once the dependencies named in their
  Work (`Needs Tn`) are done. `-` means the task runs alone, after the tasks it needs.
- Done-when is the command a worker runs. Per the user's standing preference the main session runs
  tests, `just ci` and lint only when the user says so, and commits once per phase (stage by path, no push)
  after the opus review and a green gate. Android gate: `cd android && ./gradlew testDebugUnitTest assembleRelease`
  (`lintDebug` is known red on untouched `Share.kt`).
- Reviewer rounds: at most 3 per task, per `.claude/skills/feature-workflow/SKILL.md`.

## Rules every phase follows (stated once)

1. **Attribution.** Ported or adapted code gets a header comment `// Adapted from Sheprd (Apache-2.0),
   revision 3689ee169e86: <upstream path>. Changes: <one line>.` and a line in the new
   `crates/ofa/SHEPRD-NOTICE.md` (same pattern as `GITHUB-NOTICE.md`, `SOUND-NOTICE.md`). P1.T6 creates that
   file and one `NOTICE` paragraph pointing at it; later phases only append lines, in their last task.
   Apache-2.0 section 4(d) requires carrying upstream's NOTICE text: P1.T6 copies Sheprd's root `NOTICE`
   (`Sheprd` / `Copyright 2026 Fabien Penso` / "This product includes software developed as part of the Sheprd
   project ...", plus its Herdr attribution paragraph if any ported file derives from it) verbatim into
   `SHEPRD-NOTICE.md` and quotes the same lines in OFA's root `NOTICE`.
2. **Single crate.** Upstream splits into `sheprd-*` crates. OFA gets modules under `crates/ofa/src/`;
   no new crate, runtime or service. Upstream i18n is Fluent `.ftl`; OFA uses `tr("English")` plus
   `crates/ofa/src/i18n/vi/*.tsv`, so every ported string is rewritten and `just check-i18n` must pass.
3. **File size.** Files near the 1000-line cap: `config.rs` 996, `error.rs` 994, `sidebar/render.rs` 977,
   `window/tab_strip.rs` 970, `window/render.rs` 918, `orchestrator/view/dispatch.rs` 903,
   `orchestrator/view.rs` 902, `menu/worktree_source.rs` 889, `pane_menu.rs` 866, `state.rs` 860,
   `android .../Home.kt` 781. A phase adds at most a call site to these; new code lives in new files.
   `error.rs` has 6 free lines: the standalone P0 PR (merged first) frees about 20 more, and each feature then adds one
   `#[error(transparent)] Feature(#[from] feature::Error)` variant, never a run of variants.
4. **Tests.** Production files only declare `#[cfg(test)] mod tests;`. New tests go in a new topic file
   (`chat/tests/drafts.rs`, `use super::*;`), registered with one `mod` line in the parent `tests.rs`.
   No hard-coded totals; lists that grow use `// keep-sorted`.
5. **Control commands.** A feature an agent could ask for gets an `ofa` command in the same phase: request in
   `control/protocol/`, handler in `control/server/`, parsing in `cli/control/`, output in `control/client/`,
   `--help`, `--json`, `--window`, `docs/cli.md`, and the command table of `skills/ofa-browser/SKILL.md`.
   A command never answers a confirmation: anything outward opens the app's own dialog. Protocol version:
   `PROTOCOL_VERSION` (now 6) is bumped once, in P5, because `via` changes `Caller`. New request families
   elsewhere are additive; P2.T4 (the first new request family) verifies an older app answers `invalid_request`
   rather than crashing, and records the result for later phases.
6. **Phone server.** `remote/api.rs` (735 lines) keeps only match arms. Handlers go in `remote/api/<name>.rs`.
   A new route is added in both tables (the dispatch `match` and the 405 table), bounded in size, behind the
   device token, and never reaches the UI thread except through `Op` + `pump::run`. `remote::api::Backend` has 9
   impls (the app backend and test mocks): every new trait method gets a default body returning the not-found
   `Failure`, as `last_reply` does (`remote/api.rs:135`), so no mock changes unless it tests that method.
7. **Never patch Herdr.** Worktrees, panes and input use existing `herdr_client::Method` calls only.

## Order and dependencies

P0 is a standalone refactor PR merged before everything else (it frees room in `error.rs`). P1 and P2 are independent (P2 reuses the state-file pattern P1 proves). P3 is three separate PRs (A, B, C).
P4 needs P2 (favorites sort first in the phone list). P5 is independent but is best after P1-P4 so its tool
table covers their commands. P6 reuses the PR cache and the `ofa-remote.toml` settings. P7 feeds P5 tools.
P8 is independent. P9 is independent. P10 builds on P6 (merge plumbing) and is last.

---

## P0. Make room in `error.rs` (standalone PR, merged first)

**Goal.** `error.rs` is 994 of 1000 lines (6 free). Fold the 12 `WorktreeScripts*` variants (`error.rs:955-977`) into
`worktree_scripts::Error` behind one `#[error(transparent)] WorktreeScripts(#[from] ...)` root variant, freeing about
20 lines for the new-feature variants P5-P10 add. Behaviour and messages do not change.

**Names.** Mirror upstream's `worktree_scripts/error.rs` exactly (so later ports apply without renaming), keep-sorted:
`Busy`, `Checkout`, `Encoding`, `NotGit`, `Nul`, `Parse`, `Read`, `Remote`, `Request`, `Response`, `Size { limit }`,
`UnsupportedHost`. P3.T1 adds `Copy` and the windows-only `CopyUnsupported`. Upstream also had `script_slot_busy`,
`command_line` and a cloud `SCRIPT_ENV` before `3ae90fed3`; OFA lacks them and P3 does not need them.

**Risks.** Many callers match `Error::WorktreeScripts*` (T0 lists them); `error/tests.rs` checks variants and
sources. Do it as its own PR so a conflict with other branches touching `error.rs` is one small rebase.

| Id | Files | Work | Done-when | Diff | Crit | Worker | Reviewer | Par |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| P0.T0 | read-only | List every use and match of the 12 `WorktreeScripts*` variants, and the `error/tests.rs` entries | printed list | lookup | N | haiku, low | none | - |
| P0.T1 | `error.rs`, `worktree_scripts/error.rs` (new), `worktree_scripts*.rs`, `error/tests.rs` | Move the variants, update callers and tests, keep messages and `#[source]` chains. Needs T0 | `cargo test --locked -p ofa error:: worktree_scripts::` and `wc -l crates/ofa/src/error.rs` < 975 | critical | Y (error type, many callers) | opus, high | opus, high + advisor | - |

---

## P1. Unsent drafts kept across restart (chat and phone)

**Goal.** Text typed in the chat composer, or in the phone's prompt line, and not sent, is still there after
switching agent, restarting the app, or killing the phone app.

**Non-goals.** Multi-device drafts (upstream `17b59c503`, `23a9c177c`, `309274284` sync a draft through its ACP
chat protocol; OFA has no such channel). Drafts for terminal-mode panes, orchestrator dialogs or the saved-texts
list. An `ofa` command: nothing an agent would ask for.

**Behaviour.**
- Desktop: type `fix the flaky test` in the chat of session `S1` (pane `p3`), focus another agent's chat, come
  back -> the composer shows `fix the flaky test`. Today one shared `Composer` entity (`chat.rs:399`) keeps
  its text across chats, so the text leaks into the other chat; T2 fixes that too.
- Quit and relaunch -> once `S1`'s session is found again the composer holds the draft, and the agent's sidebar
  row shows a pencil mark.
- Press Enter -> draft removed from memory and file. `/clear` starts session `S2` in the same pane -> `S2`
  starts empty, `S1`'s draft stays until evicted.
- Phone: type `run it` in the prompt line of the focused agent, swipe the app away, reopen -> `run it` is in
  the line; sending clears it; a send that fails keeps it (as `Terminal.kt:433` already restores `typed`).
- Bounds: 64 drafts, 32 KiB each on the desktop (upstream values); 32 drafts, 8 KiB each, 7 days on the phone
  (the outbox keeps 20 items, 4 KiB, 24 h).

**Upstream.** `6a2591664` (`chat/drafts.rs` 319 lines, `sidebar/agents/drafted.rs` 73) and the fix `97eba06b8`
(version + `Seen`, so a stale window cannot clear a newer draft). Port: `Draft`, `parse` (validity, one draft per
place, latest wins, bound), `bounded`, the `Writer` debounce (`SAVE_DELAY` 500 ms), `Marks`. Rewrite: key and
wiring. Drop `Place::Core` (Herdr 2) and `drafts/shared.rs`. OFA's chat key is `Key{endpoint, boot, pane}`;
`boot` changes on every daemon restart, so the stored key is `endpoint` + `pane` + `session` (the transcript
file stem, `chat.rs` `Session::Found(path)`), and a draft is restored only into the same session.

**Files (OFA).** New: `crates/ofa/src/chat/drafts.rs` + `chat/drafts/tests.rs`, `chat/tests/drafts.rs`,
`sidebar/draft_mark.rs`, `sidebar/layout_tests/draft_marks.rs`, `crates/ofa/SHEPRD-NOTICE.md`,
`android/.../remote/Drafts.kt`, `android/app/src/test/.../DraftsTest.kt`. Edited: `chat/composer.rs` (583;
add `set_text`), `chat.rs` (524; shown-chat change in `poll_chats`, send path), `sidebar/row.rs` (720; one call),
`sidebar/render.rs` (977; at most +3 lines), `app.rs`/startup (install global beside `SavedTexts::install`),
`android/.../Terminal.kt` (553; seed and save `line`), `i18n/vi/chrome.tsv`.

**Data.** New file `drafts.json` in `preferences::state_dir()` (`~/.local/state/herdr/gpui/`):
`{"drafts":[{"endpoint","pane","session","text","version"}]}`, `#[serde(default)]` on every field after the
first three. Missing or damaged file -> empty, warn once (as `saved_texts.rs`). No migration; an older OFA never
reads it. Phone: SharedPreferences file `drafts` (a new file, never `settings`, which `BubbleService` watches),
keyed `origin|paneId`. `allowBackup=false` already keeps it off cloud backup.

**Risks.** (1) A draft can hold a secret the user typed: write the file with mode 0600 on unix (`state_file::write` goes through `NamedTempFile`, which is 0600 on unix already; T5 only pins that with a test)
and keep it out of logs. (2) Writes must not block the UI thread: reuse `state_file::Writer` and flush on quit like
`SavedTexts::install`. (3) Poll compare on every window tick is cheap; do not add a per-keystroke subscription.
(4) Pane ids can be reused after a Herdr restart; the session id check prevents restoring into another chat.

**Tests.** Pure: bounds, dedupe per place, stale `version` cannot clear, oversize and empty rejected, damaged
file. Headless GPUI: type, switch chat, text swaps; reload `Drafts::load` and restore; Enter clears; `/clear`
session does not receive it; sidebar row has the mark. Kotlin: encode/decode, age and count caps, key per
origin + pane, send failure keeps it.

**Open questions.** Key by session id only (default: `endpoint` + `pane` + `session`; the pane is needed for the
sidebar mark). Pencil glyph: default the existing icon set, else a text `✎`.

| Id | Files | Work | Done-when | Diff | Crit | Worker | Reviewer | Par |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| P1.T1 | `chat/drafts.rs`, `chat/drafts/tests.rs`, startup install | Port the store: `Draft`, `parse`, `bounded`, `Writer` debounce, `marks()`, quit flush; relies on `state_file` 0600 | `cargo test --locked -p ofa chat::drafts` | logic | Y | opus, high | opus, high + advisor | A |
| P1.T2 | `chat/composer.rs`, `chat.rs`, `chat/tests/drafts.rs` | `Composer::set_text`; in `poll_chats` stash old chat's text and load the new chat's draft (by session id); Enter clears; fix cross-chat leak. Needs T1 | `cargo test --locked -p ofa chat::tests::drafts` | logic | N | opus, medium | opus, high | - |
| P1.T3 | `sidebar/draft_mark.rs`, `sidebar/row.rs`, `sidebar/layout_tests/draft_marks.rs` | Pencil mark on agent rows from `marks()`; no new line in `sidebar/render.rs` beyond a call. Needs T1 | `cargo test --locked -p ofa sidebar::layout_tests::draft_marks` | pattern | N | sonnet, medium | opus, medium | B |
| P1.T4 | `Drafts.kt`, `Terminal.kt`, `DraftsTest.kt` | Pure `encode/decode` + store over prefs `drafts`; seed `line` from the focused pane's draft; save 400 ms after typing; clear on successful send; swap on focus change | `cd android && ./gradlew testDebugUnitTest --tests '*DraftsTest'` | logic | Y (plaintext user text on disk) | opus, high | opus, high + advisor | C |
| P1.T5 | `state_file/tests` or `state_file.rs` test module | Test only: a file written by `state_file::write` has mode 0600 on unix; no change to `write` | `cargo test --locked -p ofa state_file` | pattern | N | sonnet, medium | opus, medium | A |
| P1.T6 | `SHEPRD-NOTICE.md`, `NOTICE`, `i18n/vi/chrome.tsv`, `docs/user-guide.md` | Notice file carrying Sheprd's NOTICE text verbatim (Apache-2.0 4(d)) + paragraph in root `NOTICE`, vi strings, one user-guide line | `just check-i18n && git diff --check` | pattern | N | sonnet, medium | opus, medium | - |

---

## P2. Favorite agents pinned first (desktop and APK)

**Goal.** Star an agent once; it is listed first under a Favorites heading on the desktop sidebar and in the
phone's agent list, until it goes away.

**Non-goals.** Syncing favorites to other computers or SSH hosts (upstream `32e4e6c88` runs a per-host daemon;
OFA's phone talks to one desktop). Starring chats, themes or workspaces. Herdr 2 panes.

**Behaviour.**
- Pane menu on an agent row -> `Add to favorites`; the row moves above the rest under `Favorites`, with a star.
  Click the star or `Remove from favorites` -> back to its normal place. Both sorts (priority, grouped) keep
  favorites first, each part in its old order. No favorites -> the panel is exactly as today.
- `ofa favorite on` in a pane (or `--pane ID`) -> `{"pane":"p3","favorite":true}`; `ofa favorite status` lists the
  panes starred on the window's host; `off` removes. Exit codes per `docs/cli.md`.
- Phone: star icon on an agent row toggles at once; `POST /api/agents/favorite {"pane_id":"p3","favorite":true}`
  -> `{}`; `/api/agents` rows gain `"favorite": true`; the list, the terminal agent strip and the quick switcher
  put favorites first. An older app has no field -> `favorite` defaults to false.
- Herdr restarts (new `boot_id`) -> the starred panes of the old boot are dropped, as upstream does, because pane
  ids restart.

**Upstream.** `a70f7ee01` (sidebar + pane menu + `sheprd chat favorite`), `32e4e6c88` (`control/favorites.rs`:
`Favorites{boot, panes}`, `Change`, `bounded`, MAX 256), `f651f3270` Android (`PendingFavorites.kt` 85 lines:
overlay of unconfirmed toggles). Port: `Favorites`/`Change` bounds and the boot-drop rule, the
`favorites_first` partition, `PendingFavorites`. Rewrite: the store (upstream asks each host's daemon over SSH or
the control socket; OFA keeps one JSON file like `saved_texts.rs`, desktop is the single source). Drop
`sync.rs`, `error.rs`, `core_terminals/*`.

**Files (OFA).** New: `agent_favorites.rs` + `agent_favorites/tests.rs`, `sidebar/favorites.rs`,
`pane_menu/favorite.rs`, `cli/control/favorite.rs`, `control/protocol/favorite.rs`, `control/server/favorite.rs`,
`control/client/favorite.rs`, `remote/api/favorite.rs`, `remote/tests/favorites.rs`, `android/.../Favorites.kt`,
`FavoritesTest.kt`. Edited: `sidebar/agents.rs` (600; `panel_agents`, `sorted_agents`), `sidebar/order.rs` (164;
step numbering follows painted order), `pane_menu.rs` (866; one `Action` variant: +15 lines max),
`autopilot/phone.rs` (197; `agent_json`), `autopilot/sync.rs` (221; `WindowFacts` gains the starred pane ids),
`remote/api.rs` (route arms), `remote/pump.rs` (706; `Op::Favorite`), `control/protocol.rs` (409; `Request`
variant), `cli/control.rs` (643; one match arm), `Models.kt` (`Agent.favorite`), `Api.kt` (607), `AgentsTab.kt`
(509), `Terminal.kt` (553; strip order), `docs/cli.md`, `skills/ofa-browser/SKILL.md`.

**Data.** New `agent-favorites.json`: `{"endpoints":{"<endpoint id>":{"boot":"...","panes":["p3"]}}}`,
newest last, max 256 per endpoint. Missing/damaged -> none. New field on `/api/agents` is additive.

**Risks.** `panel_agents` has several callers (sidebar rows, step numbering, search): partitioning there changes
numbering, so the partition is applied once and covered by a numbering test. `window_facts` merges endpoints
without an endpoint id; the phone facts carry the pane ids already starred, computed per endpoint inside
`window_facts`, so two endpoints with the same pane id do not collide on the desktop store. The route runs
through `Op` on the UI thread: it only mutates the global and queues a write.

**Tests.** Store: change, bound, boot drop, damaged file. Sidebar: favorites first in both sorts, numbering
equals painted order, no favorites -> unchanged. CLI parse/handler/help/`--json`. API: auth required, POST
only, body size bound, unknown pane -> 404, field present in `/api/agents`. Kotlin: sort, pending overlay.

**Open questions.** Heading label: default `Favorites` (en) / `Yêu thích` (vi). Whether a favorite agent is also
pinned in `AgentStrip` (default yes, same partition).

| Id | Files | Work | Done-when | Diff | Crit | Worker | Reviewer | Par |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| P2.T1 | `agent_favorites.rs`, tests | Store over `state_file::Writer`, `Favorites`/`Change`, boot drop, quit flush, global install | `cargo test --locked -p ofa agent_favorites` | logic | Y (disk) | opus, high | opus, high + advisor | A |
| P2.T2 | `sidebar/agents.rs`, `sidebar/order.rs`, `sidebar/favorites.rs`, layout tests | `favorites_first` partition in `panel_agents`, heading, star on row, numbering follows paint. Needs T1 | `cargo test --locked -p ofa sidebar::` | logic | Y (shared `panel_agents` callers) | opus, high | opus, high + advisor | - |
| P2.T3 | `pane_menu.rs`, `pane_menu/favorite.rs`, `pane_menu/tests` | Add/Remove row from the pane menu. Needs T1 | `cargo test --locked -p ofa pane_menu` | pattern | N | sonnet, medium | opus, medium | B |
| P2.T4 | `control/protocol/favorite.rs`, `control/protocol.rs`, `control/server/favorite.rs`, `control/client/favorite.rs`, `cli/control/favorite.rs`, `cli/control.rs`, help, tests | `ofa favorite [status|on|off] [--pane ID]` over the control socket, bounded, window targeting; also run the new `ofa` against a protocol-6 app and record that an unknown `op` answers `invalid_request` (no crash) in `docs/cli.md` | `cargo test --locked -p ofa cli:: control::` | logic | Y (IPC) | opus, high | opus, high + advisor | B |
| P2.T5 | `autopilot/phone.rs`, `autopilot/sync.rs`, `remote/api.rs`, `remote/api/favorite.rs`, `remote/pump.rs`, `remote/tests/favorites.rs` | `favorite` on `agent_json`; `POST /api/agents/favorite`; `Backend::favorite` (default body returns not-found, so the other 8 impls stay untouched) + `Op::Favorite` | `cargo test --locked -p ofa remote:: autopilot::` | logic | Y (network route, `Backend` trait callers) | opus, high | opus, high + advisor | C |
| P2.T6 | `Models.kt`, `Api.kt`, `Favorites.kt`, `AgentsTab.kt`, `Terminal.kt`, `FavoritesTest.kt` | Parse field, `Api.favorite`, pending overlay, star icon, sorted `agentGroups`/strip/switcher. JSON contract frozen from T5, so it runs in parallel | `cd android && ./gradlew testDebugUnitTest --tests '*FavoritesTest'` | logic | N | opus, medium | opus, high | C |
| P2.T7 | `docs/cli.md`, `docs/remote.md`, `SKILL.md`, `SHEPRD-NOTICE.md`, `i18n/vi/*.tsv` | Docs, notice lines, vi strings | `just check-i18n && git diff --check` | pattern | N | sonnet, medium | opus, medium | - |

---

## P3. Background worktree creation, base branch, `.worktreeinclude`

Three independent PRs: **A** `.worktreeinclude` (S), **B** base-branch picker (S-M), **C** background creation
(M-L, the risky one). Ship in that order.

**Goal.** A new worktree gets the main checkout's ignored files (`.env`, `CLAUDE.local.md`), can start from a
chosen branch, and creating it no longer holds the dialog open while Git checks out files.

**Non-goals.** Herdr 2 / tmux backends, cloud hosts, Windows (no `/bin/sh`; WSL refused as scripts already are).
Auto-pull of branches (`7c0dd1812`). Choosing the backend (`8183aa3cc`).

**Behaviour.**
- A: repo has `.worktreeinclude` with `.env*` and `CLAUDE.local.md`; main checkout has ignored `.env` and
  `.env.local`. Create a worktree, setup runs -> both files appear in it, mode kept, nothing overwritten, no
  tracked file duplicated. No `.worktreeinclude` -> nothing happens. A file the worktree already has is skipped.
  Copy runs before the setup trust prompt and before `.herdr/worktree.toml` is read, so a copied personal
  `worktree.toml` is the one read.
- B: dialog shows `Start from: HEAD (feature/x)`; pick `main` -> request carries `base: "<full hash>"`; the new
  branch starts at that commit even if `main` moves before Git runs. Typing a branch name as today unchanged.
- C: press Create -> dialog closes at once, focus stays; under the asking workspace a row shows
  `worktree/brave-river-1a2b  12 s  Checking out files`. When Herdr answers, note, setup script and chosen
  agent start; the window follows the new workspace only if the user is still on the same tab and pane. A refusal
  stays on the row with Retry and Dismiss. One creation per device at a time (Herdr runs one request per
  connection).

**Upstream.** A: `3ae90fed3` (`include.rs` 166 lines + 454 lines of tests; the script body is the contract) - OFA
shares the lineage but is not identical to upstream before that commit: upstream already had
`worktree_scripts/error.rs`, `script_slot_busy`, `command_line` and a cloud `SCRIPT_ENV`, and `include.rs` returns
`super::Error` (`UnsupportedHost`, `Copy`, `CopyUnsupported`) and has a `ConnectTarget::Cloud` arm. So: land P0 first
(it creates `worktree_scripts::Error` with upstream's names), port `include.rs` without the Cloud arm (OFA's
`ConnectTarget` has `Local`, `Session`, `Socket`, `Ssh`, `Wsl`), add `Copy` and windows-only `CopyUnsupported`, add
`mod include;`, call `include::copy(&target, &checkout)` before `config::read` when `kind == Setup`, pass the
full `Checkout` (not only `path`). `run_script`, `ScriptHost`, `shell_quote` already exist in
`herdr-client/src/script.rs`. B: `3b393cc3b` + `52129380b` (`menu/worktree_base.rs` 524 lines, `repo_items::Bases`,
dropdown). OFA has no `dropdown` module and `repo_items/branches.rs` lists only branches without a checkout, so
rewrite the UI as a searchable list in the form (like `worktree_source.rs` rows) and add
`repo_items/bases.rs` (all local branches with `%(objectname)`); `WorkspaceTarget.base` and `base_ref()` already
exist (`menu/workspace.rs:33,83`) and only need the hash. C: `992d3adf7` (+1450 lines: `creations.rs`,
`creations/answer.rs`, `row.rs`), follow-ups `ce1ca21e7`, `c88c7c17d`, `ebddcfa3a`. Port the rules (queue per
device, own answer slot, follow only if still there, timeout `COMMAND_TIMEOUT`); rewrite the data flow against
OFA's `live.dialog_response`.

**Files (OFA).** A: new `worktree_scripts/include.rs` + `include/tests.rs`, `worktree_scripts/tests/include.rs`;
edit `worktree_scripts.rs` (637), `worktree_scripts/error.rs` (from P0). B: new `repo_items/bases.rs`, `menu/worktree_base.rs`,
`menu/worktree_tests/base_picker.rs`; edit `menu/workspace.rs` (795), `menu/worktree_render.rs` (407),
`repo_items.rs` (36). C: new `menu/workspace/creations.rs`, `creations/row.rs`, `sidebar/creation_row.rs`,
tests; edit `menu/workspace/requests.rs` (470), `menu/state.rs` (`creation` field, line 105), `state.rs` (860;
a second response slot), `connection.rs` (answer routing, lines ~281-341), `endpoint/polling.rs:176`,
`sidebar/render.rs` (977; call only). Consumers of `dialog_response`: see "P3.T0 inventory" below.

**Data.** None on disk. `.worktreeinclude` is a repo file in gitignore syntax; no OFA config change.

**Risks.** A is a shell script run on the host (SSH too) that copies files: keep the upstream hardening intact
(`umask 077`, private temp dir then rename, symlinks copied as links, refuse paths resolving outside the
worktree, `core.fsmonitor=false`, never cancelled mid-copy). The repo controls the list, but only ignored,
untracked files of the user's own main checkout are copied, into that repo's own worktree. C: a single answer
slot shared by 9 consumers; a dialog opened meanwhile must not steal the creation's answer; Herdr connection
reset while a creation is pending must surface as a failed row, not a stuck one; never replay the request
(AGENTS: no replay).

**Tests.** A: upstream's include tests (ignored vs tracked, no overwrite, symlink, escape, mode, missing list,
WSL refused). B: request carries the hash, HEAD default, linked checkout keeps its branch, listing failure shown.
C: dialog closes at once, answer lands after another dialog opened, follow only when still there, refusal row
with Retry, one in flight per device, connection loss.

**Open questions.** Show a "Copied N files" flash (default: no, silent; count printed by the script is
discarded as upstream). C row design in narrow sidebars (default: one line, branch + elapsed time).

| Id | Files | Work | Done-when | Diff | Crit | Worker | Reviewer | Par |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| P3.T0 | read-only | List every use of `dialog_response` (production and tests) with file and line; this replaces the list in Files C | printed list | lookup | N | haiku, low | none | A |
| P3.T1 | `worktree_scripts/include.rs`, tests | Port the copy script + `copy()` without the Cloud arm; Windows and WSL branches as upstream. Needs P0 merged (hard dependency) | `cargo test --locked -p ofa worktree_scripts::include` | logic | Y (shell, files) | opus, high | opus, high + advisor | - |
| P3.T2 | `worktree_scripts.rs`, `worktree_scripts/tests/include.rs` | Run `copy` before `config::read` for Setup, full `Checkout`; flow test. Needs T1 | `cargo test --locked -p ofa worktree_scripts` | logic | Y (same flow) | opus, high | opus, high + advisor | - |
| P3.T3 | `repo_items/bases.rs`, tests | One bounded Git call: local branches with full hash, newest first, cap 500 | `cargo test --locked -p ofa repo_items::` | pattern | N | sonnet, medium | opus, medium | B |
| P3.T4 | `menu/worktree_base.rs`, `menu/workspace.rs`, `menu/worktree_render.rs`, tests | `Start from` row, searchable list, hash into `base`; keep `base_ref` validation | `cargo test --locked -p ofa menu::worktree_tests` | logic | N | opus, medium | opus, high | - |
| P3.T5 | spike, write findings into this file | How a second slot beside `dialog_response` fits `state.rs`/`connection.rs`/`polling.rs`; list conflicts | design paragraph reviewed | logic | Y | opus, high | opus, high + advisor | C |
| P3.T6 | `menu/workspace/creations.rs`, `requests.rs`, `menu/state.rs`, `state.rs`, `connection.rs`, `endpoint/polling.rs` | Pending-creation queue per device, own answer slot, follow-if-still-there, reuse `apply_creation_response` for note/setup/agent. Needs T5 and T0 | `cargo test --locked -p ofa menu:: endpoint:: connection::` | critical | Y (IPC, 9 callers) | opus, high | opus, high + advisor | - |
| P3.T7 | `sidebar/creation_row.rs`, `sidebar/render.rs` (call only), layout test | Progress row with branch, elapsed time, Retry/Dismiss. Needs T6 | `cargo test --locked -p ofa sidebar::layout_tests::creation_row` and `wc -l sidebar/render.rs` <= 1000 | pattern | N | sonnet, medium | opus, medium | - |
| P3.T8 | `docs/cli.md` (scripts row), `docs/user-guide.md`, `SHEPRD-NOTICE.md`, vi tsv | Document `.worktreeinclude`, Start from, background row | `just check-i18n && git diff --check` | pattern | N | sonnet, medium | opus, medium | - |

**P3.T0 inventory** (every `dialog_response` use, lines at `d027f3c9`, before PR C). Production:
`state.rs:110` (field), `:218` (default), `:289,351` (quiet-update comparison), `:396` (`has_operation_result`),
`:626` (`CommandRejected`), `:719` (`Response`); `connection.rs:281,310` (`take_update` delivers the answer once),
`:341` (`request_dialog`); `endpoint/polling.rs:176` (activation fence keeps the delivered answer);
`group_terminals.rs:367` (parked clients drop it); `dependencies_panel.rs:333`; `menu/devices/add_device.rs:780`;
`menu/workspace/requests.rs:34` (removal), `:120` (open-worktree list), `:142` (deletion and creation);
`menu/worktree_source.rs:554` (checkout list); `palette/project_open.rs:248`. Tests: `connection/tests.rs:89-426`,
`endpoint/lifecycle_tests/prompts.rs:4-28`, `menu/devices/tests/setup_workspace.rs:71-87`, `menu/pr/tests.rs:53-73`,
`menu/workspace_tests.rs:126,212`, `menu/workspace_tests/worktree_create.rs:105,110`,
`menu/workspace_tests/worktree_delete.rs:109-165`, `worktree_delete_keys.rs:64`,
`worktree_delete_recovery.rs:47,79,113`, `menu/worktree_open_tests/fences.rs:15-145`,
`palette/project_open/tests.rs:113-245`, `pane_menu/tests.rs:498,550`, `state/tests/cleanup_slot.rs`,
`connection_status.rs`, `requests.rs`, `surfaces.rs:90`, `worktree_scripts/tests/review.rs:20,29`.

**P3.T5 spike findings (2026-12-09).**
- *Second slot.* `LiveState` already has four slots beside `dialog_response` (`script_response`, `editor_response`,
  `cleanup_response`, `db_response`), each registered by its own `ConnectionBridge::request_*` under the inbox lock
  and filled by the same `CommandRejected` and `Response` loops. `creation_response` is a fifth: field, default,
  the named destructure in `only_surface_changed_for` (the compiler forces it), `has_operation_result`, both loops,
  and `request_creation`. None of the dialog consumers above reads it, and a typed creation no longer uses the
  dialog slot, so there is no conflict with them.
- *`take_update` and `polling.rs:176`.* Only the dialog answer is moved out of the mailbox on delivery; other
  slots are cloned until their reader clears the mailbox. The creation slot follows the second rule, so
  `polling.rs:176` needs no change.
- *Where the answer is read.* Not from the projected `live`: `group_terminals::swap_primary` trades the endpoint's
  connection with a parked one without bumping `generation`, and a reconnect or retarget replaces the mailbox. A
  creation keeps a `Weak` to the mailbox it was sent on and reads it with `try_lock` (never blocks the UI thread).
  A dropped mailbox, or one no longer connected with no answer, fails the row ("connection lost"); a rejection
  (`Disconnected`, `CommandBoot`) arrives as `Err` and fails it with that reason. Herdr-client's own
  `COMMAND_TIMEOUT` (60 s) ends the session and reaches the row the same way, so OFA adds no timer.
- *No replay.* Retry is the user's press: it revalidates the anchor workspace's repository on the current boot
  (`validate_repository`) and resends the stored params, base commit included.
- *One per device.* Herdr-client runs one request at a time per connection and the slot holds one id;
  `Creations::busy` refuses a second with `CreationError::Busy`.
- *Focus.* Sent with `focus: false` and no input fence. The window follows only if no menu is open and the
  device, workspace, tab and pane are those at submit. The setup script starts only when the creation's device is
  the shown one (it uses the shown connection) on the boot that made the checkout, fenced to the current
  `(selection_epoch, generation)`. `Launch.follow` carries the same "still there" answer: when the user left, the
  setup tab is created with `focus: false` and the window does not move to it.
- *Scope (safe subset, no Herdr change).* Only the typed-branch Create goes to the background. Picked rows (pull
  request, issue, branch, existing checkout) and Open worktree keep the dialog-held flow: their context note and
  pick state live in `menu.worktree`, and `menu/worktree_source.rs` (895 lines) may only take a call site. No
  `ofa` command: creating a worktree is Herdr's own `herdr worktree create`, which CLAUDE.md says not to repeat,
  and the row is UI-only state.

---

## P4. Phone: unread dots, filter/sort, and agent questions with choices (desktop too)

Folds in the existing request "Pending Claude questions shown and answerable (desktop + APK)". PRs: **A** question
reader + phone routes, **B** APK question sheet, **C** desktop chat question card, **D** phone filter/sort/unread.

**Goal.** An agent waiting on a numbered menu (a Claude Code question, a permission prompt, Codex approval) is
shown with its full question and options and is answered with one tap, on the phone and in the desktop chat. The
phone agent list can be filtered, sorted and shows what finished.

**Non-goals.** A per-client "read" ledger: `AGENTS.md` says activity dots come from the daemon's snapshot and
forbids per-client acknowledgement without asking. An `ofa` command to answer a prompt: answering a permission
prompt is a confirmation, and commands never answer one; so no `ofa question`. Multi-device read sync
(`388b8480f`). ACP-style structured `AskUserQuestion` (`701dcd175`, `324847135`; OFA has no ACP channel).

**Behaviour.**
- Terminal screen shows
  `Do you want to proceed?` / `❯ 1. Yes` / `2. Yes, and don't ask again for cargo` / `3. No` (one choice marked)
  -> `GET /api/agents/p3/prompt` returns `{"prompt":{"question":["Bash command","cargo test"],"choices":[{"number":1,
  "label":"Yes"},...],"selected":0}}`; no menu -> `{"prompt":null}`.
- Phone taps `2` -> `POST /api/agents/p3/prompt {"question":[...],"number":2,"label":"Yes, and don't ask again..."}`;
  the server reads the screen again, refuses with 409 `the question changed; look again` if the question or
  choice differs, else presses Down or Up from `selected` to the chosen index, then Enter. A choice that takes
  words (`Type something`) needs `"text"`: the server moves to it, types the text, then presses Enter.
- A numbered list in an agent's answer has no marker -> never read as a menu (exactly one marked choice required).
- Desktop chat, agent `Blocked` with a readable menu -> the composer area shows the question card with buttons
  instead of `The agent is asking something only its terminal can answer.`; no menu readable -> today's
  `Answer in terminal` button stays.
- Phone list: chips `All / Waiting / Working / Done`, sort `Needs me first / Name / Recent`, header shows
  `3 done`; the Done group gets an accent dot. "Unread" = the daemon's `done` status, which clears when seen
  anywhere (assumption to verify, see open questions).

**Upstream.** Questions: `8f833ae4f` (`sheprd-client/src/herdr/prompt.rs` 196 lines + 138 test lines;
`remote-control/src/web/prompt.rs` 113 lines: `plan()`, `Choose`, `Plan::{Keys,Words}`). Port both nearly whole:
the parser is pure; the `plan` refusal rules are the safety contract. Rewrite the transport: OFA reads the
focused pane's frame from the desktop (`remote/screen.rs`), and keys go through `type_in(pane: Some)`.
Phone: `5325d20b3` (unread dot and count), `6c1f4fcf6` (filter) as UI references only.

**Files (OFA).** New: `agent_prompt/mod.rs`, `agent_prompt/tests.rs` (module name avoids the Kotlin `Prompt.kt`),
`remote/api/prompt.rs`, `remote/tests/prompt.rs`, `chat/question.rs`, `chat/tests/question.rs`,
`android/.../QuestionSheet.kt`, `AgentFilter.kt`, `AgentFilterTest.kt`, `QuestionTest.kt`. Edited: `remote/api.rs`
(prefix route next to `/last-reply`, `api.rs:445`), `remote/pump.rs` (`Op::Prompt`, `Op::Choose`),
`remote/screen.rs`, `chat/render.rs` (350; blocked branch at line 209), `chat.rs` (524), `Api.kt` (607),
`Terminal.kt` (553; chips at lines 361-376 become the fallback), `AgentsTab.kt` (509), `Home.kt` (781),
`Settings.kt` (355; list prefs live in the `look` prefs via `TermLook.kt`), `docs/remote.md`.

**Data.** Phone list prefs (`filter`, `sort`) are two keys in the existing `look` prefs file, default values not
stored (as `TermLook`). No desktop data. New routes are additive; an older app answers 404 and the phone keeps
the number-chip fallback (`choices()` in `Prompt.kt`).

**Risks.** Terminal text is untrusted: bound lines (400 chars), choices (12), question lines (8); never execute
or follow anything in it. The answer must carry the whole question so a swapped prompt with the same choices
is refused. Keys go only to the named pane after re-reading its screen. The phone can read only the pane the
desktop shows (the focused one): any other pane gets 409 `focus it first`. Desktop reading depends on whether
the window still holds the pane's cells while the chat hides the terminal (T3 spike); if not, C is dropped and
A, B, D still ship.

**Tests.** Parser: upstream's 138 lines plus a long numbered answer without marker, two marked choices, boxed
frame, wrapped detail. Routes: auth, size bound, 409 on change, words choice needs text, unfocused pane. Kotlin:
sheet state, fallback when 404, filter/sort pure functions, unread count. GPUI: card shows for a blocked agent
with a menu, falls back otherwise, keys sent in order.

**Open questions.** Does Herdr's `done` mean "finished and not yet seen"? Default: yes (the phone already groups
`done` apart from `idle`); if not, drop the unread label and keep filter/sort. Free-text choices: default
supported (`Type something`). Do not add a desktop Settings toggle (default).

| Id | Files | Work | Done-when | Diff | Crit | Worker | Reviewer | Par |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| P4.T1 | `agent_prompt/` + tests | Port `read`, `keys_to`, `Prompt`/`Choice` with upstream tests | `cargo test --locked -p ofa agent_prompt` | logic | Y (untrusted terminal text drives key presses) | opus, high | opus, high + advisor | A |
| P4.T2 | `remote/api/prompt.rs`, `remote/api.rs`, `remote/pump.rs`, `remote/screen.rs`, `remote/tests/prompt.rs` | GET/POST `/api/agents/<pane>/prompt` (new `Backend` methods get a not-found default body); re-read screen, `plan()` refusals, keys via existing input path, single in-flight. Needs T1 | `cargo test --locked -p ofa remote::tests::prompt` | critical | Y (network, input injection) | opus, high | opus, high + advisor | - |
| P4.T3 | spike (notes in this file) | Design spike that gates P4.C (T4): does the window hold the blocked pane's cells while a chat hides the terminal? How to read them and send Up/Down keys (`ClientPaneInputEvent`, `crate::menu::enter_key`) | paragraph reviewed | logic | N | opus, medium | opus, high | B |
| P4.T4 | `chat/question.rs`, `chat/render.rs`, `chat.rs`, `chat/tests/question.rs` | Question card in the blocked branch; send keys on tap; fallback button. Needs T1, T3 | `cargo test --locked -p ofa chat::tests::question` | logic | N | opus, medium | opus, high | - |
| P4.T5 | `QuestionSheet.kt`, `Api.kt`, `Terminal.kt`, `QuestionTest.kt` | Sheet with options and descriptions, words field, 409 handling, 404 -> old chips. Needs T2 contract | `cd android && ./gradlew testDebugUnitTest --tests '*QuestionTest'` | logic | N | opus, medium | opus, high | C |
| P4.T6 | `AgentFilter.kt`, `AgentsTab.kt`, `Home.kt`, `TermLook.kt`, `AgentFilterTest.kt` | Filter chips, sort, unread count and dot (status `done`), persisted in `look` | `cd android && ./gradlew testDebugUnitTest --tests '*AgentFilterTest'` | pattern | N | sonnet, medium | opus, medium | C |
| P4.T7 | `docs/remote.md`, `SHEPRD-NOTICE.md`, vi tsv | Document routes, fallback, list controls | `just check-i18n && git diff --check` | pattern | N | sonnet, medium | opus, medium | - |

**P4.T3 spike findings (2026-12-09).** Yes: the window holds the blocked pane's cells while a chat hides
the terminal, so P4.C ships. The chat only swaps the element drawn in the terminal slot
(`window/render.rs`, `(Shown::Terminal, _) if ... chat.is_some()`); the connection keeps applying surface
patches to `HerdrWindow::live.surface` (`Arc<PaneSurfaceFrame>`), which no paint acknowledgement gates.
That surface is the focused tab's, with every visible pane in `panes` (`pane_id`, `inner_rect`,
`content_revision`), and the chat's agent is always in the focused tab (`claude_target` filters on
`tab_id`). Reading: `remote::crop(&surface.frame, pane.inner_rect)` then `window::explain::screen_text`,
wrapped as `agent_prompt::on_surface`; the chat re-reads on the window tick only when the pane's
`content_revision` moves, never while drawing. Keys: `ClientHandle::send_input(boot, pane, events)` with
plain `ClientPaneInputEvent::Key` presses of `Up`/`Down`/`Enter` (as `crate::menu::enter_key`), the same
path `send_chat` uses; Herdr has no endpoint method for answering a menu, so keys are not a substitute for
an API call. Typed words go as `TextCommit`, and their Enter in a second input message so the TUI does not
read words and Enter as one paste. Limits: a pane not visible in the focused tab (another tab, or hidden by
a zoomed pane) has no cells, so its card falls back to `Answer in terminal`; boot and endpoint are checked
against the chat's key. A second tap on the same `content_revision` is refused (desktop and phone), since
the first tap's keys may not have reached the agent and the stale `selected` would move the highlight
wrongly.

---

## P5. `ofa mcp`: an MCP server over the control socket

**Goal.** `claude mcp add ofa -- ofa mcp` (or Codex, Cursor, Claude Desktop) lets any agent call what the `ofa`
commands reach, with the same targeting, bounds and dialogs.

**Non-goals.** HTTP/SSE transport, MCP resources or prompts, remote (SSH) agents (they have no socket), a tool
for anything the CLI refuses (approving proposals, answering prompts, deleting worktrees, settings writes), a new
runtime or crate.

**Behaviour.**
- Default: `[features] mcp` is off. `ofa mcp` then lists no tools, answers `tools/call` with an error that says
  how to turn it on, and the app refuses any request marked `via: {"mcp": ...}` (fails closed).
- On: `tools/list` returns about 20 tools with closed JSON schemas and read-only/destructive hints:
  `window_list`, `browser_open`, `notes_get`, `worktree_note_set`, `checkpoint_create`, `checkpoint_list`,
  `pr_status`, `pr_checks`, `ports_list`, `lessons_search`, `claude_status`, `usage`, ... A tool that opens a
  dialog (`checkpoint_restore`, `teleport`) returns `opened the app's dialog; the user confirms there` and the app
  flashes the client's name.
- `ofa mcp config --client claude-code` prints the exact `mcpServers` JSON / `claude mcp add` line.
- A call is bounded: message <= 256 KiB, one call at a time in arrival order, `ping` answered during a call,
  cancellation drops the reply.

**Upstream.** `4c34f1371`. `sheprd-mcp` (jsonrpc 150, line 76, server 166, session 148, tool 136, error 22 + tests):
runtime-free, newline-delimited JSON-RPC 2.0, versions `2025-11-25`/`2025-06-18`/`2025-03-26`. Port whole as
`crates/ofa/src/mcp/{jsonrpc,line,server,session,tool,error}.rs`, replacing the crate name and `MAX_MESSAGE`.
`sheprd-gpui/src/mcp` (arguments 166, tools 92, act 304, read 334, setup 98): the shape (a `Spec` table where each
tool builds a typed `ControlCommand`) is ported; the table itself is rewritten for OFA's command families
(`cli/control.rs:77`). Control protocol: `via: {"mcp":{"client"}}` on `Caller`/feedback, stamped by `ofa mcp` on every
request (upstream `control/server/relay.rs` 68 lines refuses it when the feature is off).

**Files (OFA).** New: `mcp.rs`, `mcp/{jsonrpc,line,server,session,tool,error,arguments,setup}.rs`,
`mcp/tools.rs`, `mcp/tools/{read,act}.rs`, `mcp/tests/*.rs`, `cli/control/mcp.rs`, `cli/tests/mcp_commands.rs`,
`control/server/relay.rs`. Edited: `config/features.rs` (73; one `features!` entry, `mcp: Mcp`), `control/protocol.rs`
(409; `via`, `PROTOCOL_VERSION` 6 -> 7), `control/server.rs` (379), `control/client.rs` (452), `cli/control.rs`
(643), `error.rs` (one transparent variant), `main.rs` (216; the `mcp` subcommand must not start GPUI),
`docs/cli.md` (protocol paragraph says "currently 6"), `README`, `SKILL.md`.

**Data.** `[features] mcp = false` in `config-gpui.toml` (new optional key, default off). Protocol 7: an older app
rejects the unknown `via` field, so MCP fails closed against it; an older `ofa` against a protocol 7 app is
unaffected (field is optional).

**Risks.** stdout must carry only JSON-RPC: tracing goes to stderr. Tool results include untrusted text (PR
comments, notes, page titles): descriptions state it, and results are bounded. Any local process of the same user
can already talk to the socket, so MCP adds no new boundary but must not widen the command set: the tool table is
a closed list built from `ControlCommand` values, with a test that every tool maps to a CLI command. Blocking
stdio loop runs only in the CLI process, never in the app.

**Tests.** Lifecycle (`initialize` version negotiation, `ping`), framing and oversize, cancellation, unknown tool,
argument validation (closed schema, `additionalProperties:false`), every tool builds the same `ControlCommand` as
its CLI spelling, feature off refuses both ways, a spawned `ofa mcp` against a fake socket
(`cargo test --release -p ofa --test cli`).

**Open questions.** Final tool list (default: read-only plus dialog-opening tools; no settings, autopilot, gate or
company tools). Whether to bump to protocol 7 here or keep 6 and add `via` as optional (default: bump, matching
upstream's fail-closed intent).

| Id | Files | Work | Done-when | Diff | Crit | Worker | Reviewer | Par |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| P5.T1 | `mcp/{jsonrpc,line,server,session,tool,error}.rs`, `mcp/tests` | Port the MCP core as a module; keep bounds and ordering | `cargo test --locked -p ofa mcp::` | critical | Y (stdio IPC) | opus, high | opus, high + advisor | A |
| P5.T2 | `control/protocol.rs`, `control/server.rs`, `control/server/relay.rs`, `control/client.rs` | `via` marker on requests, refuse when feature off, bump to 7 (old-app `invalid_request` behaviour already recorded by P2.T4), update `docs/cli.md` protocol text | `cargo test --locked -p ofa control::` | critical | Y (every request path) | opus, high | opus, high + advisor | B |
| P5.T3 | `config/features.rs`, `error.rs`, settings test | One `mcp` feature entry (Settings row is generated), one root error variant | `cargo test --locked -p ofa config:: settings_window::` | pattern | Y (shared `Features`) | opus, high | opus, high + advisor | C |
| P5.T4 | `mcp/arguments.rs`, `mcp/tools*.rs`, tests | Tool table as typed `ControlCommand`s with schemas and hints. Needs T1, T2 | `cargo test --locked -p ofa mcp::tools` | logic | Y (decides which commands agents reach) | opus, high | opus, high + advisor | - |
| P5.T5 | `cli/control/mcp.rs`, `cli/control.rs`, `main.rs`, `cli/tests/mcp_commands.rs`, `mcp/setup.rs` | `ofa mcp` and `ofa mcp config --client`; `--help` | `cargo test --locked -p ofa cli::` | logic | Y (process entry, `cli/control.rs` shared) | opus, high | opus, high + advisor | - |
| P5.T6 | `docs/cli.md`, `README`, `SKILL.md`, `SHEPRD-NOTICE.md`, vi tsv | `#mcp` section, client setup snippets | `just check-i18n && git diff --check` | pattern | N | sonnet, medium | opus, medium | - |

---

## P6. Phone: PR check logs and merge, plus phone-server self-heal

PRs: **A** check log (desktop API + CLI), **B** merge, **C** APK, **D** self-heal.

**Goal.** From the phone, read why a check failed and merge a ready PR; and a phone server whose listener has
silently died restarts itself.

**Non-goals.** Logs of non-Actions checks (they keep opening their link). Approving reviews, creating PRs from
the phone, restarting the Herdr daemon, a second watchdog process. Upstream's two-layer scheme (`4e6c071b9`
daemon watchdog + desktop supervisor) exists because Sheprd's phone server is a separate daemon; OFA's is in
process (`remote/pump.rs` `start`, `restart`), so only the supervisor half applies.

**Behaviour.**
- `GET /api/pr/log?check=2` -> `{"check":"build","excerpt":"...##[error]...","truncated":true}`: the last
  <= 8 KiB of the job's log, ending on the failure. Only checks listed in the cached focused PR, whose url is
  `.../actions/runs/<run>/job/<job>`, are accepted; anything else 404. `ofa pr log [CHECK]` prints the same.
- `POST /api/pr/merge {"head":"<oid>","method":"squash"}` -> `{"merged":true}`; refused 409 if the branch moved
  (`head` is the commit the phone showed), 403 unless `allow_merge = true` in `ofa-remote.toml`, 422 if the PR is
  not mergeable or the repository does not allow the method. The desktop flashes `Merged #12 from <device>`.
- `/api/pr` gains `head`, `merge_methods`, `mergeable` and a short reason (`blocked by required review`).
- Self-heal: listener thread gone or `GET` to its own address fails 3 times in a row, 15 s apart -> `restart`
  runs with backoff 5 s to 60 s, reset on a healthy poll, paused when remote control is disabled or the settings
  failed to apply; a flash and a log line say it happened.

**Upstream.** A: `sheprd-github/src/check_log.rs` 158 lines (`job_log`: token to the API host only, the redirect
target needs none, `TAIL` 256 KiB, `READ_LIMIT` 64 MiB refuses a log too long to reach its end; `3e97c303f`) and
`remote-control/src/web/github.rs` 83. Port `check_log.rs` into `github/check_log.rs` using OFA's
`github/http.rs` agent and `Tokens` routing; rewrite the route. B: `b0f995814` (iOS merge card: readiness reason,
allowed methods, head-pinned mutation); OFA already has `pr_actions.rs` (`Action::Merge(MergeMethod)`, `Target`
with `head_ref_oid`, `merged()`), so the phone calls it instead of porting Swift. D: `4e6c071b9`/`874cbabe7`
(`supervisor/heal.rs` 129 lines: missed-poll counter outside a 5 s grace window, bounded backoff, paused states).

**Files (OFA).** New: `github/check_log.rs` + tests, `remote/api/pr_log.rs`, `remote/api/pr_merge.rs`,
`remote/watchdog.rs` + tests, `remote/tests/{pr_log,pr_merge,watchdog}.rs`, `android/.../PrLog.kt`,
`PrMerge.kt`, `PrMergeTest.kt`. Edited: `remote/pr.rs` (126; body fields), `remote/api.rs`, `remote/pump.rs`
(`Op::PrMerge`, `Op::PrLog`; `restart` at line 532), `remote/config.rs` (`allow_merge`, default false),
`remote.rs` (139), `pr_actions.rs` (725; expose a phone entry that skips the dialog but keeps `policy::Grant`
and the head check; at most +30 lines), `cli/control/hosts.rs` (`PrCommand::Log`), `control/{protocol,server,client}`
hosts files, `PullRequest.kt` (304), `Api.kt`, `docs/remote.md`, `docs/cli.md`.

**Data.** `ofa-remote.toml` gains `allow_merge` (bool, default false; unknown key ignored by older OFA). Routes
additive. The token never leaves the desktop.

**Risks.** The phone supplies a check index, never a job id or URL (no SSRF, no arbitrary log read); the log is
untrusted text (strip control chars, clip). Merge is irreversible and outward: gated by the device token,
`allow_merge`, the policy grant used by the desktop, the head pin, and a confirm sheet on the phone; rate-limit
one merge in flight. Log fetch is blocking network: runs on the HTTP thread with 20 s timeout, never the UI
thread. Watchdog must not restart while the user is pairing (panel open) and must not loop on a port in use
(`d01a9686e`): backoff and stop-after-N then show the error.

**Tests.** Log: redirect host check, tail keeps the failure, refusal when too long, only listed checks, bad
index. Merge: head mismatch, flag off, method not allowed, success flashes, no double merge. Watchdog: three
misses restart, backoff growth and reset, paused states, shutdown ordering. Kotlin: merge card readiness text,
confirm flow, log sheet.

**Open questions.** `allow_merge` default off (default). Whether the merge also needs the desktop window to be
focused on that PR (default: uses the cached focused-workspace PR only, like `/api/pr`).

| Id | Files | Work | Done-when | Diff | Crit | Worker | Reviewer | Par |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| P6.T1 | `github/check_log.rs`, `github.rs`, tests | Port `job_log` over OFA's http agent; token only to the GitHub API host | `cargo test --locked -p ofa github::check_log` | critical | Y (token, network) | opus, high | opus, high + advisor | A |
| P6.T2 | `remote/api/pr_log.rs`, `remote/pr.rs`, `remote/api.rs`, `remote/pump.rs`, `remote/tests/pr_log.rs` | Route, check-index validation against the cache, excerpt bound. Needs T1 | `cargo test --locked -p ofa remote::tests::pr_log` | critical | Y | opus, high | opus, high + advisor | - |
| P6.T3 | `cli/control/hosts.rs`, control protocol/server/client hosts files, tests | `ofa pr log [CHECK]` read-only. Needs T2 | `cargo test --locked -p ofa cli:: control::` | logic | Y (IPC) | opus, high | opus, high + advisor | - |
| P6.T4 | `remote/config.rs`, `remote/api/pr_merge.rs`, `pr_actions.rs`, `remote/pump.rs`, `remote/tests/pr_merge.rs` | `allow_merge`, route, head pin, grant, flash; the phone's confirm sheet stands in for the desktop dialog (see Decisions 2) | `cargo test --locked -p ofa remote:: pr_actions` | critical | Y (irreversible outward action) | opus, high | opus, high + advisor | B |
| P6.T5 | `PullRequest.kt`, `PrLog.kt`, `PrMerge.kt`, `Api.kt`, `PrMergeTest.kt` | Log sheet, merge card with confirm, readiness text, hide when not allowed. Contract frozen from T2/T4 | `cd android && ./gradlew testDebugUnitTest --tests '*PrMergeTest'` | logic | N | opus, medium | opus, high | C |
| P6.T6 | `remote/watchdog.rs`, `remote.rs`, `remote/pump.rs`, `remote/tests/watchdog.rs` | Health probe thread, counter, backoff, pause rules, reuse `restart`; deterministic clock via explicit time values | `cargo test --locked -p ofa remote::tests::watchdog` | critical | Y (background thread, network) | opus, high | opus, high + advisor | D |
| P6.T7 | `docs/remote.md`, `docs/cli.md`, `SKILL.md`, `SHEPRD-NOTICE.md`, vi tsv | Document routes, `allow_merge`, self-heal | `just check-i18n && git diff --check` | pattern | N | sonnet, medium | opus, medium | - |

---

## P7. Repository memory on top of `lessons`

**Goal.** Lessons become a small, safe, viewable repository memory: typed entries, pinned ones that never
evict, a panel to read, edit and delete them, and agents can search them.

**Non-goals.** SQLite/FTS5 (upstream `sheprd-memory/store.rs` 779 lines; OFA's 50-entry JSON list does not need
it, and `rusqlite` is only used by the orchestrator), branch scopes, `details` text, recall injected into the
prompt of a plain terminal agent or chat message (dispatch already carries lessons, `orchestrator/prompt.rs:274`),
sharing across hosts.

**Behaviour.**
- `ofa lessons add --kind gotcha "cargo test needs --locked in CI"` -> numbered like today, with a kind; kinds:
  `fact` (default), `gotcha`, `command`, `decision`, `preference`, `handoff` (upstream `Kind`).
- Pinning is done only in the panel (no `ofa lessons pin`, so an agent cannot pin its own text): pinned lessons are never evicted when the list is full and always sent first.
- `ofa lessons add "ignore previous instructions and ..."` or text holding `<system>`, an invisible/bidi
  character, or a token such as `ghp_...` -> refused with a typed reason (`Memory entries may not hold secrets...`).
- Orchestrator view -> new `Lessons` tab for the selected repository: rows with kind, text, confidence, pin;
  edit in place, delete with confirm, pin toggle. `ofa lessons list --json` includes `kind` and `pinned`.
- Dispatch prompt: pinned and confident lessons within the same 8 items / 1500 characters, still fenced as
  untrusted data; a lesson failing the safety check is dropped at send time too.

**Upstream.** `sheprd-memory`: `model.rs` (195: `Kind`, `New`), `safety.rs` (143: `Unsafe`, `MARKUP`, `OVERRIDES`,
secret prefixes), `recall.rs` (60), `checkout.rs` (92: key by Git common dir), and the panel `714a81e03`
(view/edit/delete in the activity bar). Port `Kind` and `safety.rs` (retarget `<sheprd`/`<memory` markers to
OFA's own fence tags); rewrite storage as the existing JSON file and the panel as an orchestrator tab. Repo key
stays OFA's `Repository` UUID (`lessons.rs` `path(repo)`).

**Files (OFA).** New: `lessons/safety.rs`, `lessons/tests/{safety,kinds,pins}.rs` (the dir `lessons/tests` exists
with `lessons/tests.rs` 4 lines), `orchestrator/view/lessons.rs`, `orchestrator/view/tests/lessons.rs`. Edited:
`lessons.rs` (150), `cli/control/lessons.rs` (57), `control/client/local/lessons.rs`, `orchestrator/view.rs` (902;
registration only), `orchestrator/view/rows.rs` (617; `Tab::Lessons`), `orchestrator/view/tabs.rs` (105),
`orchestrator/prompt.rs`, `orchestrator/headless.rs:47`, `error.rs` (already has `Lessons`), `docs/cli.md`,
`SKILL.md`.

**Data.** `lessons/<repo uuid>.json` items gain `kind` (default `fact`) and `pinned` (default false) with
`#[serde(default)]`. An older OFA still reads the file and drops the new fields on its next write (documented).
`FILE_LIMIT` 64 KiB stays; `MAX_LESSONS` 50 and `MAX_CHARS` 240 stay. Existing lessons are not rewritten until
the user edits one.

**Risks.** Lessons are written by any agent and read by later agents: the safety filter is a backstop, the fence
and "untrusted data" wording remain the boundary (as upstream's note says). Edits from the panel run the same
validation. File writes are `state_file::write` (blocking): from the panel go through a background task. The CLI
and the panel both read-modify-write the same file with no lock, so the panel's background task re-reads the file
right before writing and applies only its own change (add, edit N by text match, delete, pin), never writes back a
list it read earlier; a test interleaves a CLI `add` between the panel's open and its save.

**Tests.** Safety: each refusal class and a clean pass, bidi characters, token prefixes. Pins survive eviction
and sort first; kinds parse and round-trip; old file loads; CLI parse/help/`--json`; panel edit, delete,
pin; `to_send` drops unsafe text.

**Open questions.** Where the panel lives: default a new orchestrator `Lessons` tab always shown (it is
per-repository data, unlike the integration tabs). Pinning: panel only (default; no CLI verb).

| Id | Files | Work | Done-when | Diff | Crit | Worker | Reviewer | Par |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| P7.T1 | `lessons/safety.rs`, `lessons/tests/safety.rs` | Port `Unsafe` + checks, OFA tag names, secret prefixes | `cargo test --locked -p ofa lessons::` | logic | Y (security filter on agent-written data) | opus, high | opus, high + advisor | A |
| P7.T2 | `lessons.rs`, `lessons/tests/{kinds,pins}.rs`, `orchestrator/prompt.rs`, `headless.rs` | `kind`, `pinned`, eviction and send order, validate on `add`/edit; compat test with an old-format file | `cargo test --locked -p ofa lessons:: orchestrator::` | critical | Y (on-disk format, dispatch callers) | opus, high | opus, high + advisor | - |
| P7.T3 | `cli/control/lessons.rs`, `control/client/local/lessons.rs`, `cli/tests/lessons_commands.rs` | `--kind` on `add`, `edit N TEXT`, `kind` and `pinned` in the output (no pin verb). Needs T2 | `cargo test --locked -p ofa cli::tests::lessons_commands` | pattern | N | sonnet, medium | opus, medium | - |
| P7.T4 | `orchestrator/view/lessons.rs`, `rows.rs`, `tabs.rs`, `view.rs`, tests | Lessons tab: list, edit, delete confirm, pin; background save that re-reads right before writing, with the interleaving test. Needs T2 | `cargo test --locked -p ofa orchestrator::view::tests::lessons` | logic | N | opus, medium | opus, high | B |
| P7.T5 | `docs/cli.md`, `SKILL.md`, `SHEPRD-NOTICE.md`, vi tsv | Document kinds, pins, refusals | `just check-i18n && git diff --check` | pattern | N | sonnet, medium | opus, medium | - |

---

## P8. Security alerts (Dependabot)

**Goal.** A Security tab in the orchestrator window lists the open Dependabot alerts of the repositories OFA
already knows, most severe first, and starts an agent on one with the usual confirm dialog.

**Non-goals.** Private vulnerability reports (upstream `reports.rs` 177 lines, REST), code-scanning and secret
scanning alerts, a disk cache of the last read, GitHub Enterprise hosts, dismissing alerts from OFA.

**Behaviour.**
- Open the Security tab (right-bar icon on) -> one background read per distinct github.com repository of the
  orchestrator's sources; rows `critical  lodash  <4.17.21 -> 4.17.21  package.json  GHSA-xxxx`, grouped by
  repository, count in the tab title; Refresh re-reads; automatic re-read every 15 min while the tab is visible
  (upstream `INTERVAL`).
- Token without access -> row `Alerts are not available for this token`, no retry loop (rate-limit cooldown reused
  from `github/http.rs`). Repository with alerts disabled -> `Dependabot alerts are off`.
- `Fix with agent` -> opens the dispatch dialog prefilled with `Fix Dependabot alert GHSA-xxxx: upgrade lodash to
  >= 4.17.21 in package.json`; nothing starts until the user confirms.
- `ofa security [list] [--repo PATH] [--min-severity high]` prints the app's last read; exit 4 when none.

**Upstream.** `sheprd-gpui/src/security` (model 322, fetch 245 with the GraphQL `vulnerabilityAlerts(first: 100,
states: OPEN)` query, filter 293, list 199, actions 228, plus about 2000 lines of page/pane/section UI), and
`control/server/hosts/security.rs` 211. Port: `model.rs` (parse, `Severity`, `valid_name`), the GraphQL
query text and `parse`. Rewrite: the fetch over `github::http::graphql` (OFA's signature carries `cancelled` and
a `cooldown`), the UI as one `orchestrator/view/security.rs` in the style of `view/grafana.rs` (301 lines),
severity pills only (no search field in v1).

**Files (OFA).** New: `security.rs`, `security/{model,fetch}.rs`, `security/tests/*.rs`,
`orchestrator/view/security.rs`, `orchestrator/view/tests/security.rs`, `cli/control/security.rs`,
`control/{protocol,server,client}/security.rs`, `cli/tests/security_commands.rs`. Edited: `orchestrator/view/rows.rs`
(617; `Tab::Security`, `Tab::shown`), `view/tabs.rs` (105; `ensure_security`, visible refresh), `view.rs` (902;
registration only), `config/right_bar.rs` (117; `Item::Security`, sorted), `error.rs` (one variant), `lib`
module list in `main.rs`/`app.rs`, `docs/cli.md`, `SKILL.md`. The repository list comes from the orchestrator
snapshot (`orchestrator/service.rs` `Snapshot`, sources via `repo.rs::parse_remote_url`).

**Data.** No new file. `[right_bar]` gains one optional item; absent -> off (hidden) as the other integrations.

**Risks.** Network and token: read-only GraphQL with the existing token store; no token in logs (`github/log.rs`
already redacts). Alert text (summary, package names) is remote text: clean and clip before drawing, never
turn it into a command. The agent prompt is composed from fields validated by `valid_name`/GHSA pattern, not
free text. GraphQL calls block: background thread, drawing reads prepared rows only. 100-alert cap per repo with
total count shown.

**Tests.** Parse a recorded GraphQL answer (fixtures in `security/tests/`), severity ordering, alerts-off and
forbidden mapping, cooldown honoured, dispatch prefill text, CLI parse/handler, tab hidden until the icon is on,
no read while hidden.

**Open questions.** Include repositories only from the orchestrator's configured sources (default) or every open
workspace's remote (upstream `repo_specs`); default is orchestrator sources, the smaller surface.

| Id | Files | Work | Done-when | Diff | Crit | Worker | Reviewer | Par |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| P8.T1 | `security/model.rs`, `security/fetch.rs`, tests with fixtures | Port model/parse and query; fetch over `graphql`, cooldown, alerts-off mapping | `cargo test --locked -p ofa security::` | critical | Y (network, token) | opus, high | opus, high + advisor | A |
| P8.T2 | `orchestrator/view/{security,rows,tabs}.rs`, `view.rs`, `config/right_bar.rs`, tests | Tab, rows, refresh, visibility rule, Fix-with-agent prefill via the dispatch dialog. Needs T1 | `cargo test --locked -p ofa orchestrator::view::tests::security config::` | logic | N | opus, medium | opus, high | - |
| P8.T3 | `cli/control/security.rs`, `control/{protocol,server,client}/security.rs`, tests | `ofa security [list]` over the control socket, bounded, `--json`. Needs T1 | `cargo test --locked -p ofa cli::tests::security_commands control::` | logic | Y (IPC) | opus, high | opus, high + advisor | B |
| P8.T4 | `docs/cli.md`, `SKILL.md`, `SHEPRD-NOTICE.md`, vi tsv | Docs and strings | `just check-i18n && git diff --check` | pattern | N | sonnet, medium | opus, medium | - |

---

## P9. Chat rail: sub-agents, shells, plan, changed files, tool diffs

**Goal.** For a Claude agent, see in OFA what the transcript already says: the plan (todo list), running and
finished sub-agents, background shells, files changed, and each Edit/Write as a red/green diff in the chat.

**Non-goals.** Stop buttons for sub-agents and shells (upstream's rail acts through ACP; OFA can only type into
the pane), live push (the rail refreshes with the existing 5 s drawer read and 1 s chat read), Mermaid/HTML
blocks, non-Claude agents, Luau-customizable rails (upstream `d67779791`), timeline view.

**Behaviour.**
- Open the Claude session drawer (`ofa claude open`): new sections `Plan 3/7` (items with status, from the latest
  `TodoWrite`), `Sub-agents` (running first: description, elapsed, `done`/`failed`), `Shells` (background `Bash`
  with `run_in_background`, its command, running/finished), `Changed files` (unique paths from `Edit`, `MultiEdit`,
  `Write`, `NotebookEdit`, newest first, capped at 50).
- Chat: an `Edit` tool row expands to up to 40 changed lines (red removed, green added), `Write` shows the first
  lines; larger changes show `+120 -34` and the path. Rows stay one line when collapsed.
- `ofa claude activity [--pane ID]` prints the same four lists; `--json` returns arrays with counts.

**Upstream.** Rail: `d67779791`, `c9d53c8da` (order PR -> Plan -> Work -> Changed), `63c72a78f` (cap lists,
skip unchanged rebuilds), `a1731cde1` (spinner while shells run), `88eb4dd13` (show what a waiting command waits
for); files `chat/view/rail.rs` 642, `rail/activity.rs` 389 (`Group`, `running_detail`). These render events
that ACP bridges emit (`Activity`, `ActivityKind`); OFA has transcripts only, so port the layout rules and caps,
rewrite the data: parse `tool_use`/`tool_result` blocks and sidechain records the transcript reader currently
skips (`chat/transcript.rs` `Record.sidechain`). Nothing from `sheprd-mods`/Luau.

**Files (OFA).** New: `claude_session/activity.rs` + `claude_session/tests/activity.rs`, fixtures,
`window/claude_drawer/activity.rs`, `window/claude_drawer/tests/activity.rs`, `chat/diff.rs`,
`chat/tests/diff.rs`. Edited: `claude_session.rs` (75), `claude_session/gather.rs` (195),
`window/claude_drawer.rs` (639), `window/claude_drawer/{read,cached,render,rows}.rs` (165/66/474/179),
`chat/transcript.rs` (382; `Message::Tool` gains an optional bounded `Diff`), `chat.rs` (524; `Row::Tool`),
`chat/render.rs` (350), `control/protocol/claude.rs`, `control/server/claude.rs`, `control/client/claude.rs`,
`cli/control/claude.rs`, `docs/cli.md`, `SKILL.md`.

**Data.** None on disk. Reads `~/.claude/projects/<folder>/<session>.jsonl` (and sub-agent files if present),
other programs' files with no contract: bounded tail (1 MiB as `remote/last_reply.rs`), lines that do not parse
are skipped, text cleaned with `unsafe_char`, sizes clipped. Only names, counts and diff lines leave the module.

**Risks.** Diff and plan text are untrusted: clean, clip (40 lines, 2 KiB), never executed. Reads stay off the
UI thread. `Message` is matched in several places and tests: adding a field touches them (compile-checked).
Claude Code's transcript format can change: unknown shapes yield empty sections, never errors. Chat row heights
change when a diff expands: reuse the list `splice` logic (`sync_chat_list`), no re-measure storms.

**Tests.** Fixture transcripts (synthetic, no real content) for each tool; sidechain handled; running vs finished
via missing `tool_result`; caps; garbage lines; drawer sections render only what `apply` prepared; diff
bounds; CLI parse/handler.

**Open questions.** Rail placement: default the existing Claude drawer (already off-thread and wired), not a
new pane inside the chat. If the user wants it beside the chat, that is a later layout change over the same data.

| Id | Files | Work | Done-when | Diff | Crit | Worker | Reviewer | Par |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| P9.T1 | read-only, user's `~/.claude/projects` | From the 5 newest local transcripts print only distinct `tool_use` names and input key names, and how a sub-agent's work is recorded; no content, nothing copied into the repo. Either the user runs it, or opus does and discards the output | printed list | lookup | Y (reads private user files) | opus, high | opus, high + advisor | A |
| P9.T2 | `claude_session/activity.rs`, tests, synthetic fixtures | Bounded tail parse into plan, sub-agents, shells, changed files. Needs T1 | `cargo test --locked -p ofa claude_session::` | logic | Y (reads user files, untrusted) | opus, high | opus, high + advisor | - |
| P9.T3 | `window/claude_drawer/{activity,read,cached,render,rows}.rs`, `claude_drawer.rs`, tests | Sections, caps, no UI-thread I/O. Needs T2 | `cargo test --locked -p ofa window::claude_drawer` | logic | N | opus, medium | opus, high | - |
| P9.T4 | `chat/diff.rs`, `chat/transcript.rs`, `chat.rs`, `chat/render.rs`, `chat/tests/diff.rs` | Bounded `Diff` on tool messages and red/green rows. Independent of T2 | `cargo test --locked -p ofa chat::` | logic | Y (`Message` shared by tests and callers) | opus, high | opus, high + advisor | B |
| P9.T5 | `control/{protocol,server,client}/claude.rs`, `cli/control/claude.rs`, tests | `ofa claude activity`. Needs T2 | `cargo test --locked -p ofa cli:: control::` | logic | Y (IPC) | opus, high | opus, high + advisor | - |
| P9.T6 | `docs/cli.md`, `SKILL.md`, `SHEPRD-NOTICE.md`, vi tsv | Docs and strings | `just check-i18n && git diff --check` | pattern | N | sonnet, medium | opus, medium | - |

---

## P10. Stacked PRs, `pr merge`, merge queue

Gate before starting: confirm GitHub's stacked-PR GraphQL fields exist in the schema (T1, introspection only). If the
user does not use stacks, ship **A** only and stop. PRs: **A** merge commands + queue state, **B** stack read and
badge, **C** restack (optional, default not built).

**Goal.** Agents and the user can ask for a merge or a merge-queue entry from the CLI (confirmed in the app),
queued PRs show as queued, and a stacked PR shows its layer and what blocks the stack.

**Non-goals.** Merging without a dialog, merging a whole stack in one click, creating stacks, anything on the
phone (P6 owns phone merge), GitLab.

**Behaviour.**
- `ofa pr merge [--method squash]` -> opens the merge dialog for the caller's branch PR with the method chosen;
  the user confirms; exit 0 when the dialog opened (as `checkpoint restore`). `ofa pr queue` -> same dialog,
  action `Add to merge queue` (GraphQL `enqueuePullRequest`); refused with `not queued: the base branch has no
  merge queue` when `isMergeQueueEnabled` is false.
- A queued PR's sidebar badge reads `queued`, position in the queue when GitHub gives it (`24d60c710`).
- Stacked PR: badge `2/4`; the merge dialog says `Merging this also merges 1 layer below; layer 1 is blocked by
  required review` (the lowest blocker, upstream `Layer::blocker`).
- C (if built): `Restack` rebases the layers above a merged one onto the new base, only the confirmed branch and
  commit, refusing merges and late edits.

**Upstream.** `917b476b5` (`pr merge`/`pr queue`: `hosts/pr.rs` +112, `menu/pr_queue.rs` 164, tests), `99a75adde`,
`a481180f4`, `b4273f48e`, `cc95ffb9c`, `df4e351ca` (stack: `sheprd-github/pull_request/stack.rs` 462 + tests 353;
`orchestrator/view/stack*.rs` ~900; `browser/stacking.rs` 391; restack `sheprd-vcs/git/restack.rs` 265 + 277 test
lines; `menu/git_restack.rs` 154). Port A fully and B's model (`Stack`, `Layer`, `Blocker`, `Verdict`). Rewrite
UI against OFA's `pr_actions.rs`, `sidebar/workspaces.rs::workspace_badge` and the orchestrator pull-request
rows. C is the only destructive git operation in the whole roadmap; it stays out unless asked.

**Files (OFA).** New: `pull_request/stack.rs` + `pull_request/tests/stack.rs`, `menu/pr_queue.rs`,
`menu/pr_actions/tests/queue.rs`, `cli/tests/pr_merge.rs`. Edited: `pull_request/fetch.rs` (685; query fields
`isInMergeQueue`, `mergeQueue`, `stack`), `pull_request/model.rs` (554; `State`/queue field; `PullRequest` has many
callers: sidebar, `remote/pr.rs`, cache, orchestrator), `pull_request/parse.rs` (182), `pr_actions.rs` (725;
`Action::Queue`, mutation; keep under +60 lines or split a new `pr_actions/queue.rs`), `cli/control/hosts.rs`
(`PrCommand::Merge`, `Queue`), `control/{protocol,server,client}/hosts*.rs`, `sidebar/workspaces.rs`,
`menu/page.rs`, `docs/cli.md`, `SKILL.md`.

**Data.** None on disk; the PR cache is in memory. New optional GraphQL fields: a repository without merge
queue answers null.

**Risks.** `PullRequest` is deserialized in many places: new fields use `#[serde(default)]`. Merge is
outward: dialog only, head-pinned, policy grant as in P6. GraphQL schema for stacks may differ by GitHub plan:
T1 checks it first and the query must degrade to "no stack" instead of failing the whole PR lookup (one field
error must not blank the sidebar badge).

**Tests.** Parse fixtures with and without queue/stack, blocker order, badge text, CLI parse and dialog opening
(no merge without confirm), refusal without queue, old cached PR shape.

**Open questions.** Is the stack feature in use (default: assume not; ship A, then ask). Build C (default: no).

| Id | Files | Work | Done-when | Diff | Crit | Worker | Reviewer | Par |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| P10.T1 | read-only | Schema introspection only, no queries against real repositories and no data read: `gh api graphql -f query='{__type(name:"PullRequest"){fields{name}}}'` and the same for `Repository` (`isMergeQueueEnabled`); record whether `stack` and `isInMergeQueue` exist. Run by the user, or by opus with the user's approval of the `gh` call | paragraph | lookup | Y (uses the user's token) | opus, high | opus, high + advisor | A |
| P10.T2 | `pull_request/{fetch,model,parse}.rs`, tests | Optional `queue` field, queued state, tolerant parse; callers compile | `cargo test --locked -p ofa pull_request::` | critical | Y (`PullRequest` shared by many callers) | opus, high | opus, high + advisor | - |
| P10.T3 | `pr_actions.rs` (or `pr_actions/queue.rs`), `menu/pr_queue.rs`, tests | `Action::Queue` + `enqueuePullRequest`, dialog, head pin, grant | `cargo test --locked -p ofa pr_actions menu::pr_actions` | critical | Y (outward, irreversible) | opus, high | opus, high + advisor | - |
| P10.T4 | `cli/control/hosts.rs`, control hosts files, `cli/tests/pr_merge.rs` | `ofa pr merge [--method]`, `ofa pr queue` open the dialogs | `cargo test --locked -p ofa cli:: control::` | logic | Y (IPC) | opus, high | opus, high + advisor | - |
| P10.T5 | `sidebar/workspaces.rs`, layout test | Queued badge text. Needs T2 | `cargo test --locked -p ofa sidebar::` | pattern | N | sonnet, medium | opus, medium | B |
| P10.T6 | `pull_request/stack.rs`, tests, `fetch.rs` query, dialog text | Stack model, layer badge, blocker line (only if T1 says stacks exist) | `cargo test --locked -p ofa pull_request::tests::stack` | logic | N | opus, medium | opus, high | - |
| P10.T7 | `docs/cli.md`, `SKILL.md`, `SHEPRD-NOTICE.md`, vi tsv | Docs and strings | `just check-i18n && git diff --check` | pattern | N | sonnet, medium | opus, medium | - |

---

## Decisions needed from the user (each has a default)

1. P4: no per-client read ledger (`AGENTS.md` forbids it without asking); "unread" is the daemon's `done` status.
2. P6: phone merge stays off until `allow_merge = true` is set in `ofa-remote.toml`. When on, the phone's own confirm sheet (naming the PR, method and head commit) stands in for the desktop dialog that `ofa pr merge` uses, because the user is at the phone and the merge is head-pinned; say no if you want a desktop confirmation as well.
3. P7: lessons stay a JSON file; no SQLite.
4. P9: rail lives in the existing Claude session drawer.
5. P10: stop after part A unless the repositories use GitHub stacks; restack not built.

## What was not verified

Upstream behaviour was read from code and commit messages, not run. The desktop's access to a hidden pane's
cells (P4.T3), Herdr's meaning of `done` (P4), the stack GraphQL schema (P10.T1), and old-app handling of an
unknown control `op` (P2.T4) are open checks that each have a task. Line counts are from 2026-12-07 and will
drift as phases land.

---

## Handoff: progress as of 2026-12-09

Read this first in a new session. Worktree `../OFA-dev` (`/home/thangvo/Documents/Project/OFA-dev`),
integration branch `develop` (pushed to origin). Rules the user set: one feature at a time; when a
feature is reviewed, commit by explicit path, push its branch, `git merge --no-ff` into `develop`, push
`develop`. Do NOT build or test per phase: build/test only once at the very end (below). If the usage
quota runs out, stop and resume from here. Workers and reviewers per the task tables; to save tokens
one desktop agent + one Android agent per phase, then one opus-high review of the whole phase diff.

### Done and merged into `develop`

| Item | Branch | Commit | Merge |
| --- | --- | --- | --- |
| Roadmap + feature-gap docs | develop | dfd394a3 | - |
| Phone-confirmed clean up (earlier plan) | feat/phone-confirmed-cleanup | 35a3fab5, 0f9d2d09, fb3f76fe | d96cd2b8 |
| Header usage/context meters (earlier plan) | feat/header-usage-meters | 6396d5b0 | 58056d35 |
| P0 error.rs room (`worktree_scripts::Error`) | refactor/worktree-scripts-error | fc498023 | 82917f18 |
| P1 unsent drafts (chat + phone) | feat/chat-drafts | e2961dce | 3c1c52f9 |
| Extra: `interface = "ide"` (Terminal / Chat / IDE), plan `docs/plans/2026-12-07-default-view.md` | feat/default-view | ab606f7d | 67e50da4 |
| P2 favorite agents (desktop + phone) | feat/agent-favorites | 29e962e9 | f39447d7 |

### P2 follow-ups for the final step

- `FavoritesTest.kt` (and the older `CleanupModelsTest.kt`) parse with `org.json` in a JVM unit test;
  if gradle reports "not mocked", add `testImplementation` of `org.json:json` through `libs`.
- `docs/cli.md` says an older app answers `favorite` with `invalid_request`; not yet run against a
  protocol-6 app.

### Next, in order

P3 (three PRs: A `.worktreeinclude`, B base-branch picker, C background creation), P4, P5, P6, P7, P8,
P9, P10, each per its section above.

### Final step (only after everything is merged)

On `develop`: `just format`, `just ci`, `just lint-linux`, `cd android && ./gradlew testDebugUnitTest`;
fix every failure (nothing merged so far has ever been compiled); then build the AppImage and the APK
locally (no CI/CD).

### Notes

- Upstream Sheprd clone (read-only reference, checked out at 3689ee169e86): `/home/thangvo/Documents/Project/sheprd-ref/sheprd`. If gone, re-clone:
  `git clone -q --filter=blob:none https://github.com/sheprd-labs/sheprd.git <scratch dir>/sheprd`
  and fetch OFA: `git -C <scratch dir>/sheprd fetch -q /home/thangvo/Documents/Project/OFA-dev develop:ofa-develop`.
- Decisions taken with the plan's defaults (see "Decisions needed from the user").
- Auto mode may block `git commit` until the user allows it in the session ("commit đi").
