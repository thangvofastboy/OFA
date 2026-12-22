# Task actions: per-task and per-tree controls for the agent dispatch hub

Status: PLAN ONLY, not approved for execution. Revision 2 (2026-12-22): adds
the UI redesign the user chose (option A of the mockup, the Tasks tab, the
phone list and sheet) and resolves open questions 1-3 per "Decisions" at the
end. Both AGENTS.md exceptions are written (re-run, raising limits). Work
starts after the current build + review pass of the hub
(docs/plans/2026-12-21-agent-dispatch-hub.md).
Path: full

## Goal and scope

The Tasks view on the computer (`orchestrator/view/tasks*.rs`) and the phone's
Agent tasks panel (`android/.../remote/AgentTasks.kt`, `AgentTaskDetail.kt`) can
already start a task, approve or deny one, and cancel one. This plan adds the
actions the user chose on 2026-12-22.

For each task:

1. Open its pane or terminal. On the computer, focus the pane. On the phone,
   open the Home screen's terminal on that pane.
2. View the diff of the task's worktree branch against the commit it started
   from. The phone view is read only.
3. Send a message to the agent's pane.
4. Re-run a failed or cancelled task. This creates a new task with the same
   prompt and role under the same parent. It starts when the limits allow,
   else it waits for approval.

For each root task tree:

5. Edit the limits of an open tree. Raising a limit needs confirmation.
6. Pause and resume. A paused tree starts no new agents. Running agents keep
   running.
7. Clean up the worktrees of done and cancelled tasks whose work is merged.
   The confirm dialog reuses `merged_cleanup`'s checks.

And for the screen (see "UI: option A"):

8. A redesigned Tasks screen: a progress header with a stacked state bar and
   four limit gauges, approval cards pinned on top, tree rows with a state
   icon, a time bar and the elapsed time, hover actions, and a detail pane
   with the task's actions and a message box.
9. A Tasks tab of its own: one per workspace, with a strip to switch between
   root trees. Opening it again focuses it. The orchestrator's narrow Tasks
   sub-tab shows one summary card per tree, with "Open in a new tab".
10. The same model on the phone: a list with the pinned approval cards and one
   card per tree, and a bottom sheet with an action grid.
11. `ofa task open [ID]`, which opens or focuses the Tasks tab.

User decisions (2026-12-22): every action above, on both the PC and the
phone. Work starts after the current build and review pass of the hub.

Not in scope:

- A CLI or MCP command for the actions themselves. Only `ofa task open` is
  added. See "Command line and MCP".
- Automatic merging of task branches.
- Reviving dependents that were cancelled with `dependency_failed`.
- Diffs and cleanup for tasks on SSH hosts. These run only on this machine
  (see Risks).
- Any change to Herdr.

## How it works, by example

Desktop, task #3 (`code` role) failed. Its row shows a red cross, a short
time bar and `9m`; hovering it shows a Re-run button. The detail pane shows
`[Open pane] [Review changes] [Re-run]` (the buttons come from the action
matrix in "UI: option A"). A running task shows
`[Open pane] [Review changes] [Cancel task]` and a message field:

- Review changes opens a Review tab on task #3's worktree with scope
  `Against(<base commit>)`. It shows committed and uncommitted work since
  the task branched.
- Re-run adds #7, a sub-task of #3's parent with `retry_of = 3`, the same
  prompt, role, kind, model, effort and `after`. It lands like a
  spawn: `starting` within the limits, `awaiting_approval` (reason
  `max_running`, ...) over them, `queued` (reason `paused`) in a paused
  tree. The outcome line reads "Re-ran #3 as #7 (running)".
- When #7 ends, the supervisor's notice reads
  `[ofa task 7 code done, re-run of 3] Read the report with: ofa task show 7`.

Root #1's header, above the tree, shows the tree actions:
`Whole tree: [Edit limits] [Pause] [Clean up worktrees (2)] [Cancel task]`.

- Pause: the root shows a `paused` chip. `ofa task spawn` from the
  supervisor answers `{"id":8,"state":"queued","reason":"paused"}`. Resume
  clears the flag. The watcher's next pass (at most 10 s later) starts the
  queued tasks while `max_running` allows.
- Edit limits opens a dialog with the start dialog's limit rows, prefilled.
  When any value grows (or a kind is added, or the budget grows or is
  removed), the dialog lists the changes as `max_running 3 → 5` and its
  button reads "Raise limits". Saving fails with "The limits changed
  meanwhile; reopen" if the phone saved first.
- Clean up worktrees opens a dialog with one row per done or cancelled task
  that has a worktree. Each row is either removable or kept with a reason:
  `not merged`, `uncommitted files`, `ignored files only here`, `head moved`,
  `agent busy`, `archive script`, `on <ssh host>`, `workspace closed` or
  `check failed`. The button "Remove 2 worktrees" removes only the removable
  rows. Each row is checked again just before it is removed.

`ofa task open 3`, typed by an agent in any pane of a repository's
workspace, opens that workspace's Tasks tab (or focuses it) with root #1
picked in the strip and #3 selected.

Phone, task detail sheet (an action grid of at most four cells):

- Open terminal: on a task of this machine whose pane is known, the button
  routes to `Route.Home(server, startTab = TERMINAL_TAB, focusPane = pane)`,
  the existing `onOpenAgent`.
- Changes: opens `ChangesScreen` on `GET /api/tasks/{id}/changes`, without
  the feedback bar.
- Message: a text field and a Send button send
  `POST /api/tasks/{id}/message {"text": "..."}`.
- Re-run: a confirm sheet sends `POST /api/tasks/{id}/retry`. It acts at
  once after that confirm (AGENTS.md exception 2026-12-22).
- On a root, from the tree card's `⋯` menu: Pause or Resume, Edit limits (a
  sheet; a raise lists `max_running 3 → 5` and confirms on the phone, per the
  AGENTS.md exception 2026-12-22), and "Clean up on computer", which opens
  the desktop dialog. The phone does not remove worktrees itself.

## Data model

### Migration step 8 (`ledger/migrate.rs`)

Append a new step after step 7. Never edit step 7 (line 131 onward). Step 7
is in HEAD (36c1cf19), so every ledger this build has opened is already at
version 7. An edit in place would never reach those ledgers.

```sql
-- 7 → 8: task actions. A paused tree starts no agents; a re-run names the
-- task it repeats; a launched task keeps the commit it started from, which
-- its diff and its cleanup's merge check are measured against.
ALTER TABLE task_limits ADD COLUMN paused INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tasks ADD COLUMN retry_of INTEGER;
ALTER TABLE tasks ADD COLUMN base TEXT;
```

`SCHEMA_VERSION` follows from `STEPS.len()`, so no constant changes. A newer
schema is still refused by older builds (`migrate`, line 195).

### Types (`ledger/tasks.rs`, 975 lines today)

That file has room for about 25 more lines. As the first commit of P1.T1,
move `place`, `running`, `total` and `insert` (lines 745–855) into a new
`ledger/tasks/place.rs` with no change in behaviour. That frees about 110
lines.

- `Reason`: add `Paused = "paused"` in the `stored!` table (lines 143–157).
  It is stored text, and a build without step 8 cannot open the database.
- `Task`: add `retry_of: Option<i64>` and `base: Option<String>`. Update
  `task_from_row` and the `SELECT` column list.
- `NewTask`: add `retry_of: Option<i64>`. Set it in `tasks/start.rs:93`
  and `tasks/spawn.rs:59` (`None`) and in tests.
- `ledger::Launch` (line 219): add `base: Option<String>`. `None` keeps what
  was recorded. `tasks/launch.rs::worktree` passes the `commit` it already
  resolves (`base_commit`, launch.rs about line 114). Bound it with
  `check_launch` (≤ 512 bytes).

### Store API (new `ledger/tasks/controls.rs`, `impl Store`, like `approve.rs`)

- `set_paused(root, paused: bool, now) -> Result<bool>`: `UPDATE task_limits`
  where the root exists and is open (not terminal). Returns `false` when the
  root is terminal or missing. The same transaction bumps the root's
  `updated_at`. `set_paused(false)` also clears the `paused` reason of
  the tree's queued tasks, so none keeps it while it waits for a slot.
- `set_limits(root, was: &Limits, new: &Limits, now) -> Result<bool>`: runs
  in one IMMEDIATE transaction. It reads the current limits and writes only
  when they equal `was` (compare-and-set against a concurrent edit), the
  root is open, and `new` passes the same checks as `insert_root` (no zero
  `max_*`; bounds of `allowed_kinds`). Returns `false` when a check fails.
- `forget_worktree(id) -> Result<bool>`: sets `worktree` and `workspace`
  to NULL on a terminal task. This is the one write to a terminal row's
  launch columns; `set_launch` keeps refusing them (line 523).
- `paused(connection, root) -> Result<bool>`: a `pub(super)` helper used by
  `place` and `promote_queued`.
- `retried(id) -> Result<Option<i64>>`: the newest task with
  `retry_of = id`.
- `Limits::raises(&self, old: &Limits) -> bool`: true when any `max_*`
  grows, a kind is added, or the budget grows or goes from some to none.
  Used for the dialog's wording and the phone's confirm sheet.
- `Limits::adds_kind(&self, old: &Limits) -> bool`: true when
  `allowed_kinds` gains a kind. The phone route refuses it (see Phone).
- `tree_counts(root) -> Result<(u32, u32)>`: the root's `running` and
  `total`, computed by the same `place.rs` functions `place` uses. The
  gauges show these numbers, so they never drift from what the ledger
  enforces.

### Tree spend, for the budget gauge

Cost reaches a run through `run_meta.worktree`: the cost scanner attributes a
transcript line to the run whose recorded worktree contains its working
directory (`cost/worker.rs:269`, `cost/attribute.rs:20`). Task launches do
not record run meta today. `tasks/launch.rs::worktree` calls
`orchestrator::launch` and `set_launch`, and `tasks.rs::note` appends with
meta `None`. So no cost sample is keyed `task-<id>` yet. Two changes:

1. **Record the run at launch.** In `tasks/launch.rs::worktree`, after
   `set_launch` returns `Ok(true)`, call
   `store.save_meta(repo, &run_key(task.id), &RunMeta { branch, company,
   host, worktree: Some(path), member_id: None, persona: None, routine: None })`
   (`ledger/store.rs:88`). `repo` comes from `crate::ledger::repository_id`,
   as `note` computes it. A failure only logs a warning, as `note` does. Lines
   the scanner read before the meta existed join the run later through
   `unattributed_cwds` (`cost/worker.rs`, after the scan loop).
2. **Sum a tree.** `Store::spend_of_runs(repo: Uuid, runs: &[String]) ->
   Result<i64>` in `ledger/cost.rs`: `SUM(cost_micro_usd)` over
   `cost_samples` with `repo_uuid = ?` and `run_id IN (...)`, which the
   index `cost_samples_run_idx` serves. It binds at most 256 runs per
   statement and adds the chunks, so a big tree is never under-counted. The
   engine function `tasks::usage(env, root) -> Result<TreeUsage>` (new
   `tasks/usage.rs`) returns `TreeUsage { running, total, spend_micro_usd }`.
   It groups the tree's tasks by repository id and sums `run_key(id)` for
   each group. `ledger::repository_id` (`ledger.rs:99`) is a UUID v5 of the
   host and repository key (`orchestrator/location.rs:35`), so it runs no
   Git and no SSH.

The root also launches through `launch::worktree` (`tasks/start.rs:134`), in
a worktree of its own, so recording its path never claims sessions in the
main checkout. The supervisor's spend is in the gauge.

Tasks launched before this change have no run meta, so their spend counts as
$0. The gauge's help line says "Spend the cost scanner has read so far".
Nothing enforces `budget_micro_usd` today (no reader under `tasks/`), so the
budget gauge shows spend only and stops nothing (open question 8).

Usage is read only for open roots and for the root the Tasks tab shows: a
few indexed SQLite reads per root on each 5 s read, off the UI thread.

### Pause, enforced in the ledger

Three paths reach `starting`. Each one checks `paused` inside its existing
transaction:

| Path | File | Paused behaviour |
|---|---|---|
| `place` (from `insert_child`) | `ledger/tasks/place.rs` after the move | where it would return `Starting`, return `(Queued, Some(Paused))`. Every other outcome is unchanged: a limit still sends the task to approval first. |
| `promote_queued` | `ledger/tasks.rs:486` | refuse (`Ok(false)`) while paused. On promotion, clear a `paused` reason: `reason = CASE WHEN reason = 'paused' THEN NULL ELSE reason END`. |
| `approve_waiting` | `ledger/tasks/approve.rs:15` | where it would go to `Starting`, go to `Queued` with reason `paused`. It is promoted after resume, with `max_running` applied (see open question 4). |

A queued task without `after` is already promoted by the watcher
(`tasks/watch.rs:200–201`, `None => Step::Promote`), so resume needs no
watcher change. Raising `max_running` does not start tasks that wait for
approval. The user still approves them, and the dialog says so.

`total` already counts `queued` tasks (line 767), so a paused tree's queued
tasks hold their share of `max_total`, as queued tasks do today.

## Logic (`crates/ofa/src/tasks/`)

New modules, each with its own topic test file under `tasks/tests/`. Every
entry point blocks and runs off the UI thread.

### `retry.rs`: `retry(env, id) -> Result<Spawned>`

This is the user path (desktop or phone). Steps:

1. Read task `id`. Refuse with:
   - `NotFound`.
   - `NotRetriable { id, state }` unless the state is `Failed`, `Cancelled`
     or `FinishedUnreported` (open question 3, resolved; see open question 9
     for `FinishedUnreported` on the phone).
   - `RootRetry { id }` for a root. The desktop instead opens the start
     dialog, prefilled through `TaskStartPrefill` with the goal, kind,
     model and limits, so policy runs again. The phone answers 409
     `root_retry` and its sheet says "Start it again from New task".
   - `AlreadyRetried { id, by }` when `store.retried(id)` is `Some`.
     `retried` skips re-runs that were denied, so a denied re-run does not
     block re-running the original. `insert_child` repeats the check inside
     its IMMEDIATE transaction, so two taps cannot both insert. A re-run of
     the re-run stays allowed.
   - The `after` task is followed along its re-run chain: when it ended not
     done, its newest re-run (not denied) stands for it, repeatedly, until a
     task that is open or done. The re-run waits on that task (queued while
     open, starting from its branch once done). When the chain ends on a
     task that did not succeed, refuse with `DependencyNotDone { id, after }`
     naming the end of the chain: "Re-run task {after} first". Without this,
     `place` would insert a row that is cancelled at once with
     `dependency_failed`.
2. `store.insert_child(parent, NewTask { retry_of: Some(id), ..copy }, task.after_id, now)`.
   The `after` is kept because `launch::child` (`tasks/launch.rs:47–53`)
   bases a child on its `after` task's branch. Without it, a re-run of
   `code --after 2` would start from the parent's branch and miss task 2's
   work. An `after` task that is done lets `place` start the re-run at
   once; one still open queues it.
   A parent that has ended gives the ledger's `ParentNotActive` refusal
   (`ledger/tasks.rs` about line 380). Map it to `Error::ParentEnded` with
   the text "Its supervisor has ended; start a new task". Limits and pause
   apply through `place`.
3. Add a `TaskSpawned` timeline entry with actor `actor::USER` and
   `"retry_of": id`.
4. If the state is `Starting`, call `launch::child`, as `spawn.rs:97–104`
   does.

Dependents of the original that ended `cancelled`/`dependency_failed` stay
ended. The supervisor learns of the re-run when it ends (wake line below).
Open question 5 covers telling it at once.

### `message.rs`: `message(env, id, text) -> Result<()>`

1. The task must be `Running` and have a `pane`, else
   `NotOpen`/`NotLaunched`. A `Starting` agent may not be ready for input,
   and the action matrix offers Message only while running.
2. Clean the text: trim it, turn newlines and tabs into spaces, drop other
   control characters, and allow at most 4096 characters
   (`MessageTooLong`). Empty text is refused. One line, as
   `agent_message.rs:53` makes it, so a newline never submits part of the
   message early.
3. Prove the agent the way `stop` does (`tasks/report.rs:142–175`): run
   `herdr agent get` on the pane and pass the answer to `runs_own_agent`
   (`report.rs:188`), which checks the task's own kind in the terminal
   recorded at launch. Factor that call out of `stop` into
   `pub(super) fn own_agent(env, task, pane) -> Result<bool>`, used by both.
   A reused pane is refused (`NotOwnAgent`). The wake path's kind-only check
   is not enough for user text.
4. Send `herdr agent prompt <pane> <text>` through
   `host.capture_within(.., report::STALL, ..)`, as `wake::send`
   (`wake.rs:240`) does.
5. Add a `Prompted` timeline entry with actor `actor::USER` and
   `excerpt(text)`, as `orchestrator/actions.rs:307–316` does for runs.

The message is sent whatever the agent's status. The UI shows the status
next to the field (open question 6).

### `controls.rs`

- `pause(env, root)` and `resume(env, root)`: `set_paused` plus a timeline
  entry. `TimelineKind` (`ledger/timeline.rs:37`) gains `TaskPaused` and
  `TaskResumed`. Each kind needs its wire name, its `tr()` label
  (`timeline.rs` about line 107) and a vi row. Refused with `NotRoot` or `NotOpen`.
- `edit_limits(env, root, was, new) -> Result<()>`: validates as
  `start.rs:66–75` does (`ZeroLimit`), then `set_limits`. `false` gives
  `LimitsChanged`. The timeline payload carries the old and new values.

### `tidy.rs`: worktree cleanup of a tree

`scan(env, root, busy: impl Fn(&Task) -> bool) -> Result<Vec<Tidy>>` and
`remove(env, root, ids: &[i64], busy) -> Result<Vec<(i64, Removed)>>`.
`busy` is true when any live agent in the task's workspace is Working or
Blocked. That is a whole workspace, as `merged_cleanup` judges it, not one
pane. The Tasks view builds it from `self.live` (`LiveAgent.workspace_id`,
`status`, `orchestrator/view/rows.rs:267`), matching host and session as
`render.rs::same_place` does. The view holds no Herdr snapshot.

Candidates are the tree's tasks in state `Done` or `Cancelled` that have a
`worktree`. `Failed` and `FinishedUnreported` keep their worktrees for
inspection (open question 3, resolved).
Each one is judged in this order:

1. `host` is `Some`: `Kept(OnHost)`. `merged_cleanup` checks with local Git
   only (`merged_cleanup.rs:6`).
2. `task.workspace` is `None`: `Kept(WorkspaceClosed)`. A workspace that
   Herdr has closed since is not detected in the scan. Its removal fails
   with Herdr's message, which is shown on that row. The cleanup drawer's
   "unmanaged" list covers such checkouts.
3. An open task of the tree names it as `after`: `Kept(Needed { by })`.
   `launch::child` still needs its branch, and the help of
   `herdr worktree remove` does not say whether the branch goes with the
   checkout.
4. `merged_cleanup::probe(&Input { checkout: Some(worktree), repo_key: Some(repo), branch })`
   (`merged_cleanup.rs:217`). An error gives `Kept(CheckFailed)`.
5. Merged: the probed `HEAD` equals `task.base` (nothing committed), or
   `git merge-base --is-ancestor HEAD <target>` succeeds in the main
   checkout (`policy::main_checkout(repo)`). Targets, in order:
   - the branch of every ancestor task in the tree;
   - `refs/remotes/origin/HEAD` resolved;
   - local `main`;
   - local `master`.

   None succeeds: `Kept(NotMerged)`. Each call goes through
   `crate::git::git` with the probe's deadline.
6. Then `merged_cleanup`'s skip order: `report.dirty` gives `Skip::Dirty`;
   `report.ignored` gives `Skip::IgnoredFiles`; `busy(task)` gives
   `Skip::AgentBusy`, as `merged_cleanup.rs:111–116` does for the
   workspace's `agent_status`;
   `report.archive` gives `Skip::ArchiveScript`.
   `merged_cleanup::decide` is not called, because its `Candidate` needs a
   merged PR's number and head (`merged_cleanup.rs:48–53`). The `Skip`
   values are reused as they are.
7. Otherwise the task is `Removable { head }`.

`remove` re-runs the scan for the given ids. It removes only those still
`Removable` with the same `head` (else `Skip::HeadMoved`). It removes with
`herdr worktree remove --workspace <id>` with neither `--force` nor
`--trust-repository` (checked in `herdr worktree remove --help`), so the
daemon itself refuses a checkout that gained files and runs no repository
script. After a removal it calls `Store::forget_worktree(id)`, so no
button offers the checkout again. It never calls
`launch.rs::remove_worktree`, which forces. Each removal adds a timeline entry of the new kind
`TimelineKind::TaskWorktreeRemoved` (`task_worktree_removed`).

### Wake line (`tasks/wake.rs:104`)

When `child.retry_of` is `Some(n)`, `line` adds `, re-run of {n}` before the
`]`. The id is from the ledger, never from agent text.

### Errors (`tasks/error.rs`)

New variants, kept sorted: `AlreadyRetried`, `DependencyNotDone`, `LimitsChanged`,
`MessageTooLong`, `NotOwnAgent`, `NotRetriable`, `NotRoot`, `ParentEnded`,
`RootRetry`. Each gets a `refusal` mapping in `control/server/tasks.rs:533`
and `remote/tasks.rs:272`.

## Command line and MCP

AGENTS.md asks for a command when an agent could reasonably want the action,
including "open or focus a view". One is added:

- `ofa task open [ID]`: opens the Tasks tab of the caller's workspace, or
  focuses the one already open. With ID, it picks ID's root in the strip and
  selects ID. `TaskOp::Open { id: Option<i64> }` in
  `control/protocol/tasks.rs`; the handler in `control/server/tasks.rs`
  finds the caller's workspace as `ask_cancel` does (lines 172-236) and calls
  `HerdrWindow::open_tasks_tab_in` (new, see "The Tasks tab"), then, with
  ID, the view's `show_task_by_id`. It answers the existing
  `Response::Tab { reply: Reply::Opened { id, workspace } }`, as
  `ofa review` does (`control/server/tabs/arrive.rs:167`), so no new reply
  type. Exit codes: 0 when open, 5 for an unknown id (or a workspace that
  is not in a Git repository), 1 when the tab cannot open. An open dialog
  does not block it: it only shows and selects. It changes nothing and
  needs no task pane, so it confirms nothing. `--json` and `--window` as for
  every command. Parsing goes in `cli/control/task.rs`, help in
  `control/client/help.rs`, output in `control/client/tasks.rs`. No MCP
  twin: the MCP task tools cover an agent's own tree, and opening a view
  is for the user; add one if asked.

None is added for the actions themselves:

- Open pane and send message would repeat `herdr` (`herdr pane`,
  `herdr agent prompt`).
- Re-run would repeat `ofa task spawn`, which a supervisor already has. It
  can spawn the same prompt again. A user-path re-run from an agent pane
  would bypass the caller-pane rule.
- Review: `ofa review --against REV` already exists
  (`control/server/tabs/arrive.rs:310`).
- Pause, limits and cleanup are the user's controls over an agent tree. An
  agent changing them would change its own authority.

What changes in the shapes:

- `ofa task list`, `ofa task show` (`control/protocol/tasks.rs`,
  `control/client/tasks.rs`) and `task_list`/`task_show` gain `paused` on a
  root, and `retry_of` and `base` on a task.
- `spawn` may answer reason `paused`.
- `ofa tabs` lists the new tab with the new `TabKind::Tasks`
  (`control/protocol/tabs.rs:119`, `control/server/tabs.rs:55-78`).
- These change the request and reply shapes, so `PROTOCOL_VERSION` becomes
  the current value + 1, once, for all of them. `TabKind::Tasks` lands in
  P4.T2 and the bump in P3.T1; both ship in the same pull request, so no
  build with the new kind and the old version is ever released. Today it is 10
  (`control/protocol.rs:31`); re-read it on the base ref before merging. Add
  a new doc line; never edit an existing one.
- `docs/cli.md` and `skills/ofa-browser/SKILL.md`: `task open`, the `paused`
  reason ("the user paused the tree; it starts on resume") and the
  `re-run of N` notice. `task open` goes in the skill's command table ("show
  the user the task tree"). The skill's `name` stays.

## Desktop actions (`orchestrator/view/tasks*.rs`)

This section covers what each action does. "UI: option A" below covers
where it is drawn. A button appears only when the action matrix
(`tasks/actions.rs`) offers it for the task's state.

### Task detail (`render.rs:255–395` today, `render/detail.rs` after the split)

- Open pane: already there (`render.rs:369–377`, `Event::OpenRun`). It moves
  with the split.
- Review changes: shown when `task.worktree` is `Some` and `task.host` is
  `None`, read from the ledger (render never touches the disk). Emits the new `Event::OpenTaskReview { checkout: ReviewCheckout,
  workspace: String, base: Option<String> }` (`orchestrator/view/event.rs`).
  `orchestrator/tab.rs` handles it next to `OpenReviewAt` (`tab.rs:623`) by
  calling the new `HerdrWindow::open_review_for`.
- Re-run: shown for a sub-task in a retriable state with no re-run yet (the
  read adds `retried` to `Loaded`). It calls `act_on_task(id, Act::Retry)`.
  On a root it opens `open_task_start` with a prefill instead.
- Message: a `SearchInput` like `orchestrator/view.rs:280–285`, with a Send
  button, shown while the task is `Running` and `task_agent(task)` is
  `Some`. Before the field: the agent status badge. `Act::Message(text)`.
  The input lives in `Panel.message: Option<(Entity<SearchInput>,
  Subscription)>`, made in `ensure_tasks`, never in render, so
  `OrchestratorView::new` (`view.rs`, 939 lines) does not grow.
- Approve, Deny, Cancel: unchanged.

### Root controls

- Pause or Resume: `Act::Pause` and `Act::Resume`, no dialog. Pause starts
  nothing; resume starts only tasks the user already confirmed. The root's
  header, its strip chip and its summary card show a `Paused` badge
  (`tree.rs` label, YELLOW hue).
- Edit limits: a new dialog `orchestrator/view/tasks/limits.rs` that reuses
  `start.rs`'s `Limit` rows (`start.rs:48–90`, widened to `pub(super)`) and
  kinds. It shows old → new for changed values. Its button reads "Raise
  limits" when `raises` and "Save limits" otherwise. Saving calls
  `tasks::edit_limits` with the values the dialog opened with as `was`.
- Clean up worktrees: a new dialog `orchestrator/view/tasks/tidy.rs`. It
  runs `tasks::tidy::scan` on the background executor. Before that, on the
  UI thread, it computes `busy` per candidate from `self.live` into a set,
  and the closure reads that set. It
  lists the rows, then removes on "Remove N worktrees". The dialog is the
  confirmation step. The button that opens it removes nothing.
- `pub(crate) fn open_task_tidy_by_id(root, cx) -> bool`, like
  `ask_cancel_task_by_id` (`tasks.rs:271`). The phone's "Clean up on
  computer" uses it. The phone edits limits itself, so no
  `open_task_limits_by_id` is needed.

### Review for a checkout other than the focused one (`review/view/tab.rs`)

Split `open_review_tab` (`tab.rs:75`) into a function that takes an
explicit `ReviewCheckout` (`browser/location.rs:130`) and a workspace id,
and a wrapper that keeps today's focused-checkout behaviour. Then add
`pub(crate) fn open_review_for(checkout, workspace, agent, scope, window, cx)`.
The tab opens in the task's own workspace (`task.workspace`). The agent
that receives review notes is the task's live agent, passed in by the
Tasks view, or none. It is never `pick_agent` of the focused workspace,
which `open_review_tab` uses today (`tab.rs` about line 103).
The scope is:

- `Scope::Against(Revision::parse(base))` when `base` is `Some`;
- else `Scope::Branch`, which uses the PR's base or the default branch.

Today's callers stay unchanged.

All strings go through `tr()`/`trf()`, with rows in `i18n/vi/tasks.tsv`.

## UI: option A (desktop and phone)

The user chose option A of the mockup: a progress header, approval cards
pinned on top, a tree with a slim time bar per row, and a detail pane. The
phone follows the same order. The wide and narrow layouts share one model and
one renderer.

### Pure models (no GPUI, table-tested)

- `orchestrator/view/tasks/actions.rs` (new): the action matrix.
  `task_actions(task: &Task, facts: &Facts) -> Vec<TaskAction>`, where
  `Facts { retried: bool, has_pane: bool, local: bool, agent_live: bool }`
  comes from the read, and `TaskAction` is the closed enum `Approve, Deny,
  OpenPane, Review, Message, Retry, Cancel`. `tree_actions(root: &Task,
  paused: bool, tidy: usize) -> Vec<TreeAction>`, with `EditLimits, Pause,
  Resume, Tidy(usize), CancelTree`. The detail buttons, the hover icons and
  the strip read these lists; nothing else decides visibility. The matrix:

  | Action | queued | awaiting approval | starting | running | done | failed / ended without report | cancelled / denied |
  |---|---|---|---|---|---|---|---|
  | Approve, Deny | – | yes | – | – | – | – | – |
  | Open pane | – | – | with a pane | yes | pane still known | pane still known | – |
  | Review changes | – | – | – | local worktree | local worktree | local worktree | local worktree |
  | Message | – | – | – | live own agent | – | – | – |
  | Re-run | – | – | – | – | – | sub-task, not yet re-run | cancelled sub-task, not yet re-run (not denied) |
  | Cancel task | yes | yes | yes | yes | – | – | – |

  A root's Re-run opens the prefilled start dialog instead (see `retry.rs`).
  Tree actions: Edit limits, Pause or Resume, and Cancel while the root is
  open; Clean up worktrees (n) when a scan has found n removable rows (the
  count comes from the last tidy scan of that root, else the button reads
  "Clean up worktrees" without a count and the dialog scans).
- `orchestrator/view/tasks/progress.rs` (new): what the header draws.
  - `segments(tree) -> Vec<(TaskState, u32)>`: sub-task counts (the root is
    not counted, as in the mockup's "7 sub-tasks"), in the fixed order
    done, running, starting, awaiting approval, queued, failed, ended
    without report, cancelled, denied. Zero counts are left out. Each
    segment's width is its share of the sub-tasks. The legend shows one
    entry per segment with `state_label` and the count, so it needs no new
    state strings.
  - `gauges(limits, usage, tree) -> Vec<Gauge>` (no fixed-length array, per
    AGENTS.md): running
    `usage.running / max_running`, total `usage.total / max_total`, depth
    `max(task.depth) / max_depth`, budget `spend / budget` (or spend alone
    when there is no budget). `Gauge { value, limit: Option<u64>, full:
    bool }`; `full` when the value reaches the limit.
  - `time_bar(task, span, now) -> Option<(f32, f32)>`: left and width as
    shares of the tree's span. The span runs from the root's `created_at` to
    its `updated_at` when it ended, else to `now`. A task runs from
    `started_at` to `updated_at` when terminal, else to `now`. A task never
    started has no bar. Shares are clamped to 0..1, and a bar narrower than
    2 px is drawn at 2 px so a short task still shows.
  - `summary(tree, usage) -> Summary`: done, running and failed counts and
    the slots, for the card line "1/7 done · 2 running · 1 failed · 2/3
    slots".

### The Tasks tab (hosting decision)

The panel, its actions and its render are all `impl OrchestratorView`
(about 1,500 lines with `start.rs`), and its refresh loop gates on
`self.tab == Tab::Tasks`. Extracting a separate entity would rewrite the hub
code under review. Instead the Tasks tab hosts an `OrchestratorView` in a
tasks-only mode:

- `browser/location.rs`: a new `Location::Tasks { repo: OrchestratorRepo }`.
  Its title is the fixed "Tasks" (both label sites, lines 221 and 233). It is
  not a page (`is_page` false). The repository is the workspace's: the start
  dialog needs it for a new root. The strip lists every root in the ledger,
  as the Tasks sub-tab does today.
- A second constructor, `OrchestratorView::tasks_only(request, look, cx)`
  (`orchestrator/view.rs`), next to `new`, which keeps its signature, so no
  test call site changes. Both call one private `build(request, look,
  tasks_only: bool, cx)`. Tasks-only skips `Service::start` (no GitHub sync;
  `poll` and `refresh` already handle `service: None`), pins `tab` to
  `Tab::Tasks`, hides the sub-tab bar, and makes `render` call
  `render_tasks` directly. `view.rs` is at 939 lines; this adds about 20.
  If it would pass 960, the task moves `new`'s body into a new
  `orchestrator/view/build.rs` in the same change.
- `orchestrator/tab.rs`: `ensure_orchestrator` accepts both locations and
  picks the constructor; the restore filter in `poll_orchestrators` (line
  447) matches both; `existing_orchestrator_tab` keeps matching only
  `Location::Orchestrator`, so the two tabs never stand in for each other.
  Views of both kinds live in `self.orchestrators`, so `poll_orchestrators`
  feeds look, live agents and visibility to the Tasks tab, and its events
  reach `orchestrator_event`.
- Tasks-only views are left out where a full orchestrator is meant:
  `orchestrator_views()` (`tab.rs`) skips them, so routine delivery
  (`view/dispatch/routine.rs:197`, which would otherwise hand the
  workspace's staged routine to the Tasks tab), the gate and retry lookups
  (`orchestrator/window.rs:155-202`) and host sampling never see them.
  `poll_orchestrators` iterates `self.orchestrators` directly for the
  look and live feed. `menu/settings.rs:212` skips them on refresh. A test
  stages a routine with a Tasks tab open and checks the orchestrator tab
  receives it.
- New `orchestrator/tab/tasks.rs` (`tab.rs` is at 786 lines):
  `existing_tasks_tab(scope, workspace, cx)`,
  `open_tasks_tab(window, cx)` for the focused workspace, and
  `pub(crate) open_tasks_tab_in(workspace, checkout, window, cx) ->
  Option<TabId>`. It mirrors `open_orchestrator_in`: one tab per workspace,
  and reopening moves it to the active group and focuses it. To pick a
  task, the caller then calls the view's new `show_task_by_id(id, answer,
  cx)`, which reads the task off the UI thread as `ask_cancel_task_by_id`
  does, picks its root in the strip, selects it, and tells `answer` whether
  the id exists. The file also handles `Event::OpenTasksTab { root }` from
  the narrow sub-tab.
- Every `Location` match: `window/render.rs:692` (draw it as the
  orchestrator tab is drawn), `control/server/tabs.rs:55-78` (`TabKind::Tasks`,
  location = the checkout), `control/protocol/tabs.rs:119` (`TabKind::Tasks`),
  `control/server/tabs/arrive.rs:264` and `:302` (matched as needed),
  `browser/closed.rs:261` (reopening a closed Tasks tab focuses an open one),
  `browser/view/render.rs:51` (icon `icons/fan-out.svg`),
  `browser/native.rs:308` (not native).
- Entry points: the sub-tab's "Open in a new tab" buttons and
  `ofa task open`. No command-palette entry is added (`controls.rs` is at
  924 lines and is a shared registry); add one later if the user asks.

### Desktop layout

The Tasks tab draws the wide layout. The orchestrator's Tasks sub-tab draws
the narrow one. The layout is chosen by the host (tasks-only or not), not by
a measured width: `inbox.rs:59` measures the window, not the pane, and the
popup is narrow while the window is wide. When the Tasks tab sits in a
narrow group, its two columns wrap (`flex_wrap`, the left column with a
480 px minimum), so the detail pane drops below the tree instead of
clipping.

Wide (Tasks tab), top to bottom:

1. **Root strip.** One chip per root, open roots first, newest first, at
   most `MAX_ROOTS` (50), in a horizontally scrolled row. A chip shows the
   state icon, `#id`, the title cut to 32 characters, a `Paused` badge, and
   a YELLOW count badge of the tree's tasks awaiting approval. "New task"
   sits at the end. `Panel.root: Option<i64>` holds the pick; the newest
   open root is picked by default.
2. **Tree header.** The root's state badge, `#id`, title, the "Supervisor"
   chip, `kind:model`, branch (mono, muted) and elapsed. Below: the stacked
   bar (6 px, rounded, one segment per `segments` entry) and its legend on
   the left; "Whole tree:" and the tree actions on the right, with refresh.
   Below that, four gauges in a row: "Running at once", "Sub-agents in
   all", "Nesting depth", "Budget: $5.00" (or "No budget"). Each shows
   `value / limit` and a 4 px meter; a full meter uses YELLOW.
3. **Two columns**: the left takes the rest, the detail pane is 400 px.
   - **Approval cards**, pinned above the tree: every task awaiting approval
     in any root (so the strip hides none), with the existing
     `render_approval` card (`render.rs:117`), plus "waiting 4m" and the
     parent `#id`.
   - **Filter**: "All", "Open", "Failed" chips (`Panel.filter`, a closed
     enum). "Open" keeps non-terminal tasks and their ancestors; "Failed"
     keeps failed and ended-without-report tasks and their ancestors.
   - **Tree rows**, one per task of the picked root: indent by depth (the
     existing `pl(8 + 16 * depth)`), state icon, `#id` (mono, muted), title
     (truncated), role chip, `kind:model` chip, an "After #N" badge (BLUE)
     while queued behind `after`, the 110 px time bar, and the elapsed time
     (38 px, right-aligned, mono). A cancelled or denied title is muted.
   - **Hover actions**: on the hovered or selected row, icon buttons for
     Open pane, Review changes and Message (Message selects the row and
     focuses the field), taken from `task_actions` in that order. A failed
     row shows a Re-run button ("Retry") instead. Cancel is never a hover action.
     `Panel.hovered: Option<i64>`, set by `on_hover`.
   - **Detail pane**: state badge, `#id`, title and elapsed; "Task actions"
     and the buttons from `task_actions` (the first one primary, Cancel
     styled as danger); the message field and Send while Message is
     offered; a facts grid (Agent with effort, Role, Parent, Branch,
     Worktree, Host "this machine" or the SSH host, Sub-tasks with their
     states and "waits for this task"); then Prompt and Report blocks as
     today. Nothing selected: "Pick a task to see its details".

Narrow (the orchestrator's Tasks sub-tab and its popup):

- A header row: approval count badge, "New task", refresh, and an
  `icons/external.svg` button "Open in a new tab" that opens the Tasks tab.
- The approval cards, pinned.
- One summary card per root: state icon, `#id`, title, elapsed, a `↗`
  button (`icons/external.svg`, "Open in a new tab", opens the Tasks tab on
  that root), the stacked bar, and the `summary` line. An ended tree's card
  is drawn at 75% opacity.
- Clicking a card expands that tree in place in one column: header,
  gauges, tree rows, then the detail pane below the tree. The same
  renderer draws both layouts with a `columns: bool` argument.

### Colours and icons

- Desktop colours come only from the theme palette: `look.hue(tree::state_hue(state))`
  for icons, segments, time bars and badge dots (`Look::hue` passes the
  palette entry through `theme.ink`), and `look.wash(..)` for badge and
  card fills. Text drawn on a filled segment or primary button picks its
  ink with `contrast::ink(fill, ..)` at 4.5:1 (`contrast.rs:128`). No hex
  value is added. The mockup's colours are approximations of the Navy theme.
- State never relies on colour alone. `tree::state_icon(state)` returns an
  icon from `assets/icons`, each a different shape: done `check.svg`,
  running `status-solid-working.svg`, starting and queued
  `status-outline-idle.svg` (hollow circle), awaiting approval `bell.svg`,
  failed and ended without report `status-outline-blocked.svg` (circled
  cross), cancelled and denied `close.svg` (plain cross). Not `x.svg`: it is
  the X logo. The icon set may change at review; the rule may not.
- Every icon button has a tooltip with its label.

### Strings

Reuse these existing keys (checked in `i18n/vi/*.tsv`; vi as the mockup
shows them): "Tasks" (tab title, Công việc), "Running at once", "Sub-agents
in all", "Nesting depth", "Budget: ${}", "No budget", "Pause", "Cancel
task", "Open pane", "Review changes", "Retry" (the Re-run button, Thử lại),
"Message to agent…", "Send", "Supervisor", "New task", "Approve", "All",
"Open", "Failed", "Agent", "Roles", "Parent", "Branch", "Host", "Worktree",
"Prompt", "this machine", and every state and reason label.

New keys, with their vi rows in `i18n/vi/tasks.tsv` (vi from the mockup
where it shows one):

| English | vi |
|---|---|
| Open in a new tab | Mở trong tab mới |
| Whole tree: | Cả cây: |
| Filter: | Lọc: |
| Task actions | Action của task |
| Edit limits | Sửa giới hạn |
| Resume | Tiếp tục |
| Paused | Đã tạm dừng |
| Clean up worktrees | Dọn worktree |
| Clean up worktrees ({}) | Dọn worktree ({}) |
| ${} spent | đã dùng ${} |
| Spend the cost scanner has read so far | Chi phí bộ quét đã đọc tới giờ |
| After #{} | Sau #{} |
| waiting {} | chờ {} |
| Sub-tasks | Task con |
| {}/{} done · {} running · {} failed · {}/{} slots | {}/{} xong · {} đang chạy · {} lỗi · {}/{} suất chạy |
| Pick a task to see its details | Chọn một task để xem chi tiết |

`just check-i18n` reports 0 problems. The phone's new strings
(`agent_tasks_*` in `values/strings.xml` and `values-vi/strings.xml`) use
"tác vụ", as the existing 40 `agent_task*` entries do: for example "Mở
terminal", "Xem thay đổi", "Nhắn agent", "Thử lại", "Sửa giới hạn", "Tạm
dừng", "Tiếp tục", "Dọn trên máy tính", "Nâng giới hạn?".

### Phone layout (`AgentTasks.kt`, `AgentTaskDetail.kt`)

List (Tasks › Agent tasks):

- Top bar as today (title, refresh, "+ New task").
- Approval cards pinned above the trees, for every waiting task: badge,
  `#id`, title, agent and reason, and full-width Deny and Approve buttons at
  least 40 dp tall.
- One card per root: state icon, `#id`, title (bold), elapsed, and a `⋯`
  menu with the tree actions (Edit limits, Pause or Resume, Clean up on
  computer, Cancel). Below: the stacked bar, then gauge chips "2/3 running",
  "6/8 total", "depth 2/2", "$1.84/$5". Then the tree rows (at least 44 dp):
  indent guide, state icon, `#id`, title, and either the elapsed time, an
  "After #N" badge, or a Re-run button ("Thử lại") on a failed row.

Detail bottom sheet (tap a row):

- State badge, `#id`, elapsed; title; one muted line `kind:model · role ·
  parent #N · branch`.
- An action grid of at most four cells from the Kotlin action function
  (below): icon plus label, at least 52 dp tall. The first cell is primary,
  Cancel is the danger cell. The matrix yields at most four actions in any
  state.
- The message field and Send while Message is offered; then Prompt, Report
  and the sub-task rows.
- Re-run and a limits raise each open a confirm sheet; after it, the phone
  calls the route directly.

Colours: `AgentTaskState.color()` (`AgentTasks.kt:85`) maps running and
starting to `Palette.good`, done to `Palette.accent`, awaiting approval to
`Palette.warn`, failed and ended without report to `Palette.bad`, queued to
`Palette.muted`, cancelled and denied to `Palette.line`. Text on a fill uses
`Palette.theme.on(fill)` (`Theme.kt:44`). No hex value is added. Done no
longer shares running's colour. Each row also shows the state icon, so
colour is never the only cue.

The phone uses "tác vụ" for task, as `values-vi/strings.xml` already does.

## Phone

### Routes (`remote/tasks.rs`, `remote/tasks/run.rs`)

All routes sit under `/api/tasks`, behind the token and `terminal_gate`,
which `route` already applies before the path is read (`remote/tasks.rs:112`).
`target()` (`remote/tasks.rs:141`) gains one GET action. A GET on the other
actions answers 405, and a POST on `changes` answers 405.

| Route | Body | Calls | Answer |
|---|---|---|---|
| `GET /api/tasks/{id}/changes` | — | `review::changes_in(input, scope)` off thread; local tasks only | the `Changes` JSON of `/api/changes` (caps `MAX_FILES` 300, `MAX_LINES` 4000, `MAX_CHARS` 400 in `review/phone.rs`); 409 `on_host` for SSH tasks; 404 `no_worktree` |
| `POST /api/tasks/{id}/message` | `{"text"}` ≤ 4096 chars | `tasks::message` | `{}`; 409 `not_own_agent`, `not_open` |
| `POST /api/tasks/{id}/retry` | `{}` | `tasks::retry` | the `Spawned` JSON; 409 `root_retry`, `already_retried`, `parent_ended`, `not_retriable` |
| `POST /api/tasks/{id}/pause`, `/resume` | `{}` | `tasks::pause`/`resume` | `{"paused": bool}`; 409 `not_root` |
| `POST /api/tasks/{id}/limits` | `{"was": limits, "limits": limits}` parsed by the existing `limits()` (line 213) | `edit_limits`, lowering or raising, after the phone's confirm sheet. A raise needs the root `running`. | `{}`; 409 `limits_changed`, `not_root`, `not_running` (a raise on a root that is not running); 403 `kinds_on_computer` when `allowed_kinds` gains a kind |
| `POST /api/tasks/{id}/tidy` | `{}` | `TaskAsk` (below), then `open_task_tidy_by_id` on the app thread | `{"asked": true}`: the dialog opens on the computer; 409 `no_window`, `window_busy` |

`review::changes` (`review/phone.rs:44`) becomes `changes_in(input, scope)`,
and `changes(input)` calls it with `Scope::Uncommitted`, so `/api/changes`
does not change. The task input is
`Input { checkout: Some(worktree), repo_key: Some(repo), branch }`, with the
scope chosen as on the desktop.

`GET /api/tasks` (`run.rs::list`, line 79) also returns `"trees"`: one
entry per open root, as `{"root", "paused", "limits", "running", "total",
"spend_micro_usd"}` from `tasks::usage` (the phone computes the depth from
the rows). Ended roots get no entry, so each 5 s poll runs Git only for
open trees; an ended tree's card shows its bar and counts, not gauges.

Opening a dialog on the computer (`tidy` only): the
remote has no caller workspace, unlike `control/server/tasks.rs::ask_cancel`
(lines 172–236). A new pump op `TaskAsk(Ask)`, next to `TaskOrigin`
(`remote/pump.rs:142`, `171`, `703`), runs on the app thread:

1. It finds a window whose snapshot shows a workspace of the root's
   repository, matched as `run.rs::repo_of` (line 196) does.
2. It calls `open_orchestrator_in(workspace, checkout)`
   (`orchestrator/tab.rs:171`).
3. It refuses with 409 `window_busy` when `has_dialog()`.
4. It calls `open_task_tidy_by_id`.

With no such window it answers 409 `no_window`: "Open the repository in
OFA on the computer".

`Call` (`remote/tasks.rs:61`) gains `Changes`, `Limits`, `Message`, `Pause`,
`Resume`, `Retry` and `Tidy`. `summary` adds `paused` (roots), `retry_of`,
`retried` (derived from the tree's rows: some task's `retry_of` names it; no
extra query), `worktree: bool` and `local: bool` (`host` is `None`), so the
phone's action function can decide Open terminal, Changes and Re-run from a
list row. `detail` keeps its shape.

Which actions the phone may confirm, under AGENTS.md. Each route acts
directly once the phone's confirm sheet (where there is one) is accepted;
none waits for the computer except cleanup:

- Message: yes. Typing into a pane is what `/api/terminal/input` already
  does behind the same gate.
- Pause and resume: yes. Resume starts only tasks inside limits the user
  confirmed (the 2026-12-21 exception).
- Lowering limits: yes, at once.
- Raising limits: yes, after the phone's confirm sheet. AGENTS.md exception
  (user decision 2026-12-22): "the phone may confirm raising the limits of a
  running agent task tree (running and total agents, depth, budget);
  cleaning up task worktrees still confirms on the computer." A new allowed
  kind is not in that list, so the route refuses it (403
  `kinds_on_computer`) and the phone's sheet has no kind field; the
  computer's Edit limits dialog adds kinds.
- Re-run: yes, after the phone's confirm sheet. AGENTS.md exception (user
  decision 2026-12-22): "the phone may confirm re-running a failed or
  cancelled agent task as a new task under the same parent, inside the
  limits the user confirmed; beyond a limit it waits for approval."
  `retry` lands through `place`, so the limits apply.
- Worktree cleanup: no. The computer confirms. The cleanup rule already
  keeps worktrees with an open pane computer-only (`cleanup/phone.rs:38`),
  and a task's pane usually is open.

### Android

Layout and colours: see "Phone layout" above. Files:

- `Models.kt`: `AgentTask` gains `paused`, `retryOf`, `retried`,
  `worktree` and `local`; `AgentTaskList` gains `trees:
  Map<Long, AgentTreeUsage>` (`paused`, `limits`, `running`, `total`,
  `spendMicroUsd`).
- `Api.kt`: `taskChanges`, `messageTask`, `retryTask`, `pauseTask`,
  `resumeTask`, `editTaskLimits` and `askTaskTidy`, next to `cancelTask`
  (line 300).
- New `AgentTaskActions.kt`: the pure Kotlin twin of the action matrix,
  `taskActions(task): List<TaskAction>` and `treeActions(root, paused)`,
  and the pure `segments(rows)` for the stacked bar. Unit-tested against
  the same table as the Rust one.
- `Changes.kt:94`: `ChangesScreen` takes `load: suspend () -> Changes` and
  `onFeedback: (suspend (List<Note>) -> Unit)?`. `null` hides the notes and
  the send bar. `Home.kt:914` passes today's two calls.
- `AgentTaskDetail.kt`: the sheet per "Phone layout": the action grid, the
  message field, the read-only `ChangesScreen`, and the Re-run confirm
  `AlertDialog`. "Open terminal" calls `onOpenAgent(server, pane)`.
- New `AgentTaskTree.kt`: the pinned approval cards, the tree card (stacked
  bar, gauge chips, `⋯` menu) and the tree rows, moved out of
  `AgentTasks.kt` (297 lines) so neither file grows past a few hundred.
- New `AgentTaskLimitsSheet.kt`: the Edit limits sheet (running, total,
  depth, budget; no kinds), reusing `NewAgentTaskSheet`'s limit fields
  (`AgentTasks.kt:254`). On a raise it lists the changes and asks to
  confirm before it sends.
- `AgentTasks.kt`: `color()` per "Phone layout"; the panel wires the new
  pieces.
- `TasksTab.kt:112` (one line; the file is already 1,167 lines) and
  `HubScreen.kt:349`: pass `onOpenAgent` down to `AgentTasksPanel`.
  `MainActivity.kt:240` already routes it to `TERMINAL_TAB` with
  `focusPane`.
- Strings in `values/strings.xml` and `values-vi/strings.xml`.

### Web (PWA, `crates/ofa/assets/remote/`)

User request 2026-12-22: the agent dispatch hub also gets a web UI. OFA
already serves a small PWA from `remote/` (`assets.rs` embeds `index.html`,
`app.js`, `app.css`; `docs/` covers its CSP and token rules). It has no Tasks
screen today.

- A new "Tasks" view in the PWA uses the same `/api/tasks*` routes as Android
  (list with `trees`, show, approve, deny, cancel, re-run, message, pause,
  resume, limits; cleanup asks the computer through `TaskAsk`). No new route.
- Layout follows option A: wide screens show the root strip, progress header
  (stacked state bar, gauges), pinned approval cards, the tree with time bars
  and the detail pane side by side; below 720 px it collapses to the phone
  layout (list, then a detail sheet).
- Code goes in a new `tasks.js` and `tasks.css`, embedded and served by
  `assets.rs` like `app.js`, so `app.js` only gains the tab and a hook. Every
  value is set with `textContent`; no inline script or style, so the CSP
  stays as it is. Same token, `terminal_gate` and terminal-secret handling as
  the existing pages.
- Actions the phone may confirm (AGENTS.md exceptions of 2026-12-21/22) are
  confirmed in the page with a confirm step; worktree cleanup only opens the
  computer's dialog. The web page is another phone-side client and gets no
  wider authority than Android.
- Refresh: poll `GET /api/tasks` every 5 s while the view is visible, paused
  when the page is hidden.
- Strings: the PWA's existing language handling (en/vi) for every new label.
- Tests: an `assets.rs` test that the new files are served with the right
  content type and CSP; a remote test that the Tasks view's routes stay behind
  the token. Manual: the page in a desktop browser and a phone browser.

## Risks

- **Unbounded deletion.** Cleanup deletes checkouts. Mitigations:
  - local only;
  - never forced;
  - re-probed just before each removal (same head);
  - ancestry proven with Git;
  - `merged_cleanup`'s dirty, ignored-files and archive-script refusals;
  - the computer confirms.

  A task branch merged by squash is not an ancestor of its target, so it
  reads `not merged` and stays. That is the safe side. Say so in the
  dialog's help line.
- **Pane reuse.** A message to a reused pane would type user text into
  another agent. `runs_own_agent` (kind plus terminal id) guards it.
- **Authority growth.** Raising limits lets the supervisor start more
  agents without asking. The computer's dialog and, per the AGENTS.md
  exception, the phone's confirm sheet may raise running, total, depth and
  budget on a running tree. Only the computer adds an allowed kind. Every
  change goes to the timeline with its old and new values.
- **Saved Tasks tab on an older build.** `browser/store.rs::parse` fails the
  whole saved tab list on an unknown `location.kind`, so going back to an
  older build after opening a Tasks tab loses the saved tabs. Accepted (a
  downgrade is rare).
- **Spend accuracy.** The budget gauge counts only transcripts the cost
  scanner attributed to `task-<id>`. Tasks launched before this change, and
  agents whose transcripts the scanner does not read, count $0. The gauge's
  help line says so. The budget is shown, not enforced (open question 8).
- **Tasks-only drift.** A tasks-only `OrchestratorView` must not start the
  GitHub worker or take routines, gates or host sampling meant for the
  workspace's orchestrator. `orchestrator_views()` leaves it out, and tests
  cover both.
- **Pause semantics.** Pause is enforced only in the three ledger paths. A
  launch handed off before the pause still runs. The plan accepts this;
  pause never stops agents.
- **Rows from before step 8.** Old rows have `base` NULL. Their diff falls
  back to `Scope::Branch`, and their cleanup checks ancestry only.
- **Merge hotspots:**
  - `control/protocol.rs` (`PROTOCOL_VERSION` and its doc lines), shared
    with docs/plans/2026-12-21-cleanup-wider-scan.md;
  - `docs/cli.md`;
  - the skill;
  - `TimelineKind` and `tasks::Error` (keep-sorted);
  - `i18n/vi/tasks.tsv`;
  - `browser/location.rs` `Location` and `control/protocol/tabs.rs`
    `TabKind` (both serialize by name, so the new `tasks` name is a
    saved-file and wire contract; append the variant).
- **File limits.** `ledger/tasks.rs` is at 975 lines (moved first, see
  above). `orchestrator/view/tasks/start.rs` is at 534 and `render.rs` at
  500, so `render.rs` is split by a pure move before any UI work, and new
  dialogs, the header and the cards go in new files. `view.rs` is at 939
  (the tasks-only constructor adds about 20) and `tab.rs` at 786 (the opener goes in
  `tab/tasks.rs`). Each UI task's done-criteria include
  `just check-file-size`. `TasksTab.kt` (1,167) is Kotlin, outside the
  limit, but gets a one-line change only.
- **Windows.** Nothing new is platform gated. It is not verified on Windows.

## Testing

Each task writes its failing test first.

- **Ledger** (`ledger/tests/tasks/controls.rs`, new):
  - `forget_worktree` on a terminal row, refused on an open one;
  - `set_paused(false)` clears the queued tasks' `paused` reason;
  - migration 7 → 8 on a version-7 file with rows;
  - `place` paused gives queued/`paused`, while a limit still goes to
    approval first;
  - `promote_queued` refused while paused and clears the reason after;
  - `approve_waiting` paused gives queued;
  - `set_limits` compare-and-set conflict, zero refused, terminal root
    refused;
  - `Limits::raises` and `Limits::adds_kind` tables;
  - `retried`;
  - `tree_counts` equals what `place` enforces (a tree at `max_running`).
- **Spend** (`ledger/tests/cost.rs`, `tasks/tests/usage.rs`, new):
  `spend_of_runs` sums only the named runs of one repository and chunks the
  list; a launch records run meta for `task-<id>` with the worktree; a
  sample in that worktree is attributed to it; `usage` groups by repository.
- **Engine** (`tasks/tests/{retry,message,controls,tidy}.rs`, new):
  - retry: each refusal (including `DependencyNotDone`), the
    parent-ended mapping, the paused tree, `retry_of` and `after` kept,
    the wake line text;
  - message: bounds, newlines turned into spaces, control characters
    dropped, a `Starting` task refused, a reused pane refused (a fake
    `herdr` as in `tasks/tests/stop.rs`);
  - tidy: each kept reason and removable, with temp Git repos (a merged
    branch, an unmerged one, nothing committed, dirty, ignored `.env`,
    head moved between scan and remove, needed as an open task's `after`,
    no workspace, agent busy), and that remove never passes `--force`
    or `--trust-repository` (the fake `herdr` records its arguments).
- **Review**: `changes_in` with `Against` on a temp repo; `/api/changes`
  unchanged (existing tests).
- **Control**: list and show JSON fields; the protocol version doc line;
  `task open` parsing, help, `--json` output, the handler opening the tab
  and selecting ID (P3.T1), its exit codes (unknown id 5), and
  `TabKind::Tasks` in `ofa tabs`.
- **Remote** (`remote/tests/task_actions.rs`, new): one table-driven test
  with the terminal off covers every new route, GET and POST, and expects
  403 `terminal_disabled`. The same table with the terminal on expects no
  403. Also: methods (405), body bounds (a 4097-char message gives 400), a
  raise on a running root applies, a raise on a root that is not running
  gives 409 `not_running`, an added kind gives 403 `kinds_on_computer`,
  `tidy` answers `asked`, and `GET /api/tasks` carries `trees` for open
  roots only.
- **Desktop models** (`orchestrator/view/tests/task_model.rs`, new): the
  action matrix as a table over every `TaskState` (from `TaskState`'s own
  list, no hard-coded count); `segments` order and zero skipping;
  `gauges` full flags; `time_bar` clamping, a never-started task, a running
  task ending at `now`.
- **Desktop tab** (`orchestrator/view/tests/tasks_tab.rs`, new, headless):
  opening twice gives one tab and focuses it; `show_task_by_id` picks the
  task's root and answers an unknown id; the tab is restored after a
  restart; `existing_orchestrator_tab` ignores it; a tasks-only view has no
  service and is not in `orchestrator_views()`; a staged routine reaches the
  orchestrator tab, not the Tasks tab.
- **Desktop layout** (`orchestrator/view/tests/task_actions.rs`, new,
  headless): the detail buttons and hover icons by state, the strip's
  approval badge, the filter chips, the narrow cards and "Open in a new
  tab", the limits dialog wording on a raise, and the tidy dialog rows.
- **Android**: unit tests for the model parsing of the new fields and
  `trees`; `taskActions` against the same matrix table as Rust; `segments`;
  `color()` per state.
- **Smoke** (once, at the end):
  - `just test-live <herdr>`: start a tree, spawn a stub child, fail it,
    re-run it, pause, spawn (queued/paused), resume (starts), merge the
    child branch into the supervisor's branch, then clean up its worktree;
  - send a message to a live stub agent.
- **Gates**: `just format`, `just ci`, `just lint-linux`,
  `just lint-windows`, Android `compileDebugKotlin` and
  `testDebugUnitTest`. Native UI check on a desktop: the Tasks tab wide and
  in a narrow group, the orchestrator popup's cards, long titles and branch
  names, the strip with many roots, light and dark themes (palette contrast
  of segments, badges and time bars), hover and focus of the row actions.
  On the phone: the list and sheet on a narrow screen, light and dark.

## Open questions (each with a default)

1. **Raising limits from the phone.** Resolved 2026-12-22: the phone may
   raise running, total, depth and budget on a running tree after its own
   confirm sheet (AGENTS.md exception). Lowering applies at once. Adding an
   allowed kind stays on the computer (403 `kinds_on_computer`).
2. **Re-run from the phone.** Resolved 2026-12-22: allowed after the
   phone's confirm sheet (AGENTS.md exception); the route acts directly.
3. **Which states.** Resolved 2026-12-22 (default kept): re-run for
   `failed`, `cancelled` and `finished_unreported`, not `denied`. Cleanup
   for `done` and `cancelled` only. `failed` and `finished_unreported` keep
   their worktrees for inspection.
4. **Approval in a paused tree.** Default: an approved task goes to
   `queued` (reason `paused`). After resume it starts only when a running
   slot is free, unlike an unpaused approval, which starts at once.
   Alternative: approval starts at once even when paused.
5. **Telling the supervisor about a re-run at once.** Default: no. It
   learns when the re-run ends (`re-run of N` in the notice). Risk: it may
   re-spawn the same work meanwhile. Alternative: an immediate fixed line
   `[ofa task 7 started by the user, re-run of 3]`. This needs a second
   notice kind in `wake.rs`.
6. **Message to a busy agent.** Default: send at once whatever the status
   (Working, Idle or Blocked), to a `Running` task only. The UI shows the
   status beside the field. Alternative: hold until Idle, as notices are
   held.
7. **SSH-host tasks.** Default: no Open terminal on the phone, no diff, no
   cleanup. The detail says "only for tasks on this computer". The desktop
   Open pane already works for them.
8. **Budget enforcement.** Nothing stops a tree at its budget today. Default:
   the gauge shows spend against the budget and turns YELLOW when it is
   reached; nothing is stopped. Alternative: `place` sends new spawns to
   approval (a new reason `max_budget`) once spend reaches the budget. That
   needs the spend inside the ledger transaction and is a separate plan.
9. **Re-run of `finished_unreported` from the phone.** The AGENTS.md
   exception names "a failed or cancelled agent task". Default: the phone
   treats ended-without-report as failed (it is drawn red with failed, and
   the mockup's matrix groups them). If the user reads the exception
   narrowly, the phone hides Re-run for it and the desktop keeps it.
10. **Mockup gaps, plan kept.** The mockup shows both "Xem diff" and
    "Review" in the detail; the plan has one "Review changes" (one row in
    the mockup's own matrix). The mockup's cleanup note says "merged or
    pushed" and lists denied tasks; the plan removes only ancestry-proven
    merged worktrees of done and cancelled tasks (denied tasks never had
    one). The mockup's tab title "Task #41 · ..." would mean one tab per
    tree; the decision is one Tasks tab with a strip, titled "Tasks".
    Default: the plan's version of each.

## Phases

Severity follows feature-workflow: "critical" means on-disk data or
deletion, process launch or IPC, or shared callers.

Base: take `git stash create` of the working tree at the start of P1 (the
tree is dirty, as for the hub) and record the sha here. A task's diff is
`git diff <base> -- <its files>`.

### Order

```
P1.T1 → P1.T2 ─┬─ P2 (T1 → T2; T3 alongside) ─────────────┐
               └─ P4.T1 → P4.T2 ───────────────────────────┤
                                                           ├─ P3.T1, P3.T2 (alongside P4.T3+)
                                                           └─ P4.T3 → P4.T4 → P4.T5 ─┬─ P4.T6
                                                                                     └─ P5.T1 → P5.T2 → P5.T3
                                                               all of the above → P6
```

Within a phase, tasks that share a file run one after the other, as noted.
Across phases, the write-sets of tasks that run at the same time are
disjoint: P2 edits `tasks/*`, `review/*`, `ledger/timeline.rs` and the
refusal arms; P4.T1–T2 edit `orchestrator/view/tasks*`, `orchestrator/tab*`,
`browser/*`, `window/render.rs` and `control/*/tabs*`; P3.T1 edits
`control/*/tasks*`, `control/protocol.rs`, `control/client/help.rs` and
`cli/control/task.rs`; P5.T1 edits `remote/*` only.

### P1: ledger and spend (T1 then T2: both edit `tasks/launch.rs`)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P1.T1 | `ledger/migrate.rs`, `ledger/tasks.rs`, new `ledger/tasks/place.rs`, new `ledger/tasks/controls.rs`, `ledger/tasks/approve.rs`, `ledger.rs` (re-exports), `ledger/tests/tasks.rs` (mod line), new `ledger/tests/tasks/controls.rs`; every exhaustive `Reason` match, such as `orchestrator/view/tasks/tree.rs:104` (`reason_label`, + vi row in `i18n/vi/tasks.tsv`); every `Task {`/`NewTask {`/`Launch {` literal, found with `grep -rn 'NewTask {\|Launch {' crates/ofa/src` (today `tasks/start.rs`, `tasks/spawn.rs`, `tasks/launch.rs`, which records `base`; `control/client/tasks.rs` and the tests in `remote/tests/tasks.rs`, `orchestrator/view/tests/tasks.rs`, `tasks/tests/*.rs`, `control/*/tasks/tests.rs`, `ledger/tests/tasks*.rs`, `cleanup/docker/running/tests/ledger.rs`) | First, a pure move into `place.rs`. Then step 8, `Reason::Paused`, the `retry_of`/`base` fields, pause in `place`/`promote_queued`/`approve_waiting`, `set_paused` (clears the reason), `set_limits` (compare-and-set), `forget_worktree`, `retried`, `tree_counts`, `Limits::raises`, `Limits::adds_kind` | `cargo build -p ofa --all-targets` compiles; `cargo test -p ofa ledger:: tasks::` green; `just check-file-size` passes | logic, on-disk data | critical | opus high | opus high + advisor |
| P1.T2 | `ledger/cost.rs` (`spend_of_runs`), `ledger/tests/cost.rs`, `tasks/launch.rs` (save run meta after `set_launch`), new `tasks/usage.rs`, `tasks.rs` (mod line, re-export `TreeUsage`), `tasks/tests.rs` (mod line), new `tasks/tests/usage.rs` | run meta for `task-<id>` at launch, so the cost scanner attributes its transcripts; the bounded spend sum; `tasks::usage` (running, total, spend) | `cargo test -p ofa ledger:: tasks:: cost::` green; a test proves a sample in a task worktree lands on `task-<id>` | logic, on-disk data, shared cost attribution | critical | opus high | opus high + advisor |

### P2: engine and review entry points (after P1; T1 then T2; T3 alongside both)

T1 and T2 both edit `tasks.rs`, `tasks/tests.rs`, `tasks/error.rs`,
`ledger/timeline.rs`, the `refusal` arms in `control/server/tasks.rs:533`
and the `response` arms in `remote/tasks.rs:272`, so they run one after the
other. Each one adds its own error variants together with their refusal
and response arms, so every phase compiles. T3 shares no file with them.

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P2.T1 | new `tasks/{retry,message,controls}.rs`, `tasks/report.rs` (`own_agent` factored out of `stop`), `tasks/wake.rs` (line), `tasks.rs`, `tasks/tests.rs`, `tasks/error.rs`, `control/server/tasks.rs` (`refusal` arms), `remote/tasks.rs` (`response` arms), `ledger/timeline.rs` kinds + labels (`TaskPaused`, `TaskResumed`) and their vi rows in `i18n/vi/integrations.tsv` (where "Task ended" lives), new `tasks/tests/{retry,message,controls}.rs` | retry (keeps `after`), message (`Running` only, with the `own_agent` proof), pause/resume/edit_limits, wake `re-run of N` | `cargo build -p ofa --all-targets` compiles; `cargo test -p ofa tasks::` green | new logic, launch/IPC | critical | opus high | opus high + advisor |
| P2.T2 | new `tasks/tidy.rs`, `tasks.rs`, `tasks/tests.rs`, `tasks/error.rs` and its arms (if needed), `ledger/timeline.rs` (`TaskWorktreeRemoved` + label) and its vi row in `i18n/vi/integrations.tsv`, new `tasks/tests/tidy.rs` | scan and remove per the order above; never forced, never trusting the repository; re-probe; `forget_worktree` | `cargo test -p ofa tasks::tests::tidy` green; the fake `herdr` sees neither `--force` nor `--trust-repository` | new logic, deletion | critical | opus high | opus high + advisor |
| P2.T3 | `review/phone.rs` (`changes_in`), `review.rs` (re-export), `review/view/tab.rs` (`open_review_for` + split) | entry points for a task checkout; today's callers unchanged | `cargo test -p ofa review::` green | shared callers | critical | opus medium | opus high |

`TimelineKind` lives in `ledger/timeline.rs`, which P1 does not touch. T1
and T2 each add their own lines there, in the name table and the label
`match`.

### P4: desktop UI (T1 and T2 after P1, alongside P2; T3 after P2; T1 → T6 in order)

Every P4 task edits `orchestrator/view/tasks.rs` (T2 to T6 also
`i18n/vi/tasks.tsv`), so they run one after the other. The logic they call is already in place:
pure models first, then the tab shell, then the screens.

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P4.T1 | `orchestrator/view/tasks/render.rs` (split), new `tasks/render/detail.rs` (detail + overlay, moved as they are), new `tasks/actions.rs`, new `tasks/progress.rs`, `orchestrator/view/tasks.rs` (mod lines), `orchestrator/view/tests.rs` (mod line), new `orchestrator/view/tests/task_model.rs` | First a pure move of `render.rs` into two files, no behaviour change. Then the pure action matrix and the progress model (`segments`, `gauges`, `time_bar`, `summary`) | existing `orchestrator::view::tests::tasks` green unchanged; `task_model` tests green; `just check-file-size` passes | refactor + pure logic | normal | opus medium | opus high |
| P4.T2 | `browser/location.rs`, `browser/closed.rs`, `browser/view/render.rs`, `browser/native.rs`, `window/render.rs`, `control/server/tabs.rs`, `control/server/tabs/arrive.rs`, `control/protocol/tabs.rs` (`TabKind::Tasks`), `control/client/tabs.rs` (kind text), `orchestrator/view.rs` (`tasks_only` constructor; new `orchestrator/view/build.rs` if it would pass 960 lines), `orchestrator/tab.rs` (`orchestrator_views()` filter, restore, constructor pick), `orchestrator/view/dispatch/routine.rs` and `menu/settings.rs` (skip tasks-only views, if the filter does not already cover them), new `orchestrator/tab/tasks.rs`, `orchestrator/view/event.rs` (`OpenTasksTab`), `orchestrator/view/tasks.rs` (`Panel.root`, `show_task_by_id`), `i18n/vi/tasks.tsv`, new `orchestrator/view/tests/tasks_tab.rs`, `orchestrator/view/tests.rs` (mod line) | the Tasks tab shell: `Location::Tasks`, the tasks-only view without the GitHub worker and out of `orchestrator_views()`, one tab per workspace that reopening focuses, restore after restart, the root pick. The screen still draws today's tree | `cargo test -p ofa orchestrator:: browser:: control::` green; `tasks_tab` tests green; `just check-file-size` passes | UI plumbing, saved state | critical | opus high | opus high + advisor |
| P4.T3 | new `tasks/render/header.rs` (strip, header, stacked bar, legend, gauges, tree actions Pause/Resume and Cancel), `tasks/render.rs` (wide layout, pinned approvals, filter, rows with icon, time bar, elapsed, hover icons), `tasks/tree.rs` (`state_icon`, paused badge), `orchestrator/view/tasks.rs` (`Panel.filter`, `Panel.hovered`, `Act::Pause`/`Resume`, `Loaded.usage` read through `tasks::usage`), `i18n/vi/tasks.tsv`, new `orchestrator/view/tests/task_actions.rs` | option A's header and tree per "Desktop layout"; colours from `look.hue`/`look.wash`, ink from `contrast::ink` | headless tests green; `just check-i18n` reports 0 problems; `just check-file-size` passes | UI, many files | normal | opus medium | opus high |
| P4.T4 | `tasks/render/detail.rs` (buttons from the matrix, message field, facts grid), `orchestrator/view/tasks.rs` (`Act::Retry`, `Act::Message`, `Panel.message`, `Loaded.retried`), `orchestrator/view/event.rs` (`OpenTaskReview`), `orchestrator/tab.rs` (one match arm), `orchestrator/tab/tasks.rs` (handler calling `open_review_for`), `i18n/vi/tasks.tsv`, `orchestrator/view/tests/task_actions.rs` | the detail pane: Review changes, Re-run (root opens the prefilled start dialog), Message, Open pane, Cancel; hover actions call the same acts | headless tests green; `just check-i18n` 0 problems | UI + user text into a pane | critical | opus medium | opus high + advisor |
| P4.T5 | new `tasks/limits.rs`, new `tasks/tidy.rs`, `tasks/start.rs` (`Limit` to `pub(super)`), `orchestrator/view/tasks.rs` (dialog fields, `has_dialog`, `open_task_tidy_by_id`), `tasks/render/detail.rs` (overlay arms), `tasks/render/header.rs` (Edit limits and Clean up buttons), `i18n/vi/tasks.tsv`, `orchestrator/view/tests/task_actions.rs` | the Edit limits dialog (raise wording, compare-and-set error) and the Clean up dialog (background scan and remove) | headless tests green; `just check-i18n` 0 problems | UI + deletion trigger | critical | opus high | opus high + advisor |
| P4.T6 | new `tasks/render/cards.rs`, `tasks/render.rs` (narrow branch, in-place one-column expand), `orchestrator/view/tasks.rs` (`Panel.expanded`), `i18n/vi/tasks.tsv`, `orchestrator/view/tests/task_actions.rs` | the narrow sub-tab: summary cards, "Open in a new tab" buttons emitting `OpenTasksTab` | headless tests green; `just check-i18n` 0 problems | UI | normal | opus medium | opus medium |

### P3: command line (after P2 and P4.T2; alongside P4.T3 to P4.T6)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P3.T1 | `control/protocol.rs` (version + doc line), `control/protocol/tasks.rs` (`TaskOp::Open`, list/show fields), `control/client/tasks.rs`, `control/client/help.rs`, `cli/control/task.rs`, `control/server/tasks.rs` (`open` handler, `refusal` arms), `mcp/tools/tasks.rs` (if outputs are typed there), tests in `control/*/tasks/tests.rs` and `cli/tests/task_commands.rs` | `paused`, `retry_of` and `base` in list/show; reason `paused`; `ofa task open [ID]`; one protocol bump (current + 1) covering these and P4.T2's `TabKind::Tasks` | `cargo test -p ofa control:: cli:: mcp::` green | pattern, IPC | critical | opus medium | opus high + advisor |
| P3.T2 | `docs/cli.md`, `skills/ofa-browser/SKILL.md`, `docs/multi-agent.md` | `task open`, the `paused` reason, the re-run notice, the user actions described for agents | `git diff --check`; paths and links reviewed | docs | normal | sonnet medium | opus medium |

P3.T2 runs alongside P3.T1.

### P5: phone (T1 after P4.T5; T1 → T2 → T3)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P5.T1 | `remote/tasks.rs`, `remote/tasks/run.rs` (list `trees`), `remote/pump.rs` (`TaskAsk` op), `remote/tests.rs` (mod line), new `remote/tests/task_actions.rs` | the routes in the table; the GET action in `target()`; the summary fields; `trees` for open roots; raises within the AGENTS.md exception (`not_running`, `kinds_on_computer`); `TaskAsk` for tidy | `cargo test -p ofa remote::` green, including the table-driven 403 test with the terminal off and on | pattern, security | critical | opus high | opus high + advisor |
| P5.T2 | `Models.kt`, `Api.kt`, new `AgentTaskActions.kt`, `AgentTasks.kt` (`color()` only), tests under `android/app/src/test/.../remote/` | parsing of the new fields and `trees`; the Kotlin action matrix and `segments`; the colour map | `./gradlew compileDebugKotlin testDebugUnitTest` green | pure logic, pattern | normal | sonnet medium | opus medium |
| P5.T3 | `AgentTaskDetail.kt`, new `AgentTaskTree.kt`, new `AgentTaskLimitsSheet.kt`, `AgentTasks.kt`, `Changes.kt`, `Home.kt` (ChangesScreen call), `TasksTab.kt` (one line), `HubScreen.kt`, `values/strings.xml`, `values-vi/strings.xml`, tests | the list and sheet per "Phone layout"; confirm sheets for Re-run and raises | `./gradlew compileDebugKotlin testDebugUnitTest` green | UI, many files | normal | sonnet high | opus medium |

### P6: smoke and gates

Run the smoke from Testing once. Then run every gate and the final advisor
review. Report the native checks that were not run.

## Decisions (user, 2026-12-22)

- UI: option A from the mockup (tree + detail split under a progress header,
  approval cards pinned on top, a slim time bar per row). Desktop and phone.
- The new tab holds the whole Tasks screen with a strip to switch between
  root trees; opening it again focuses the existing tab.
- Open question 1 resolved: the phone may raise limits (AGENTS.md exception
  2026-12-22); lowering stays immediate.
- Open question 2 resolved: the phone may confirm Re-run (AGENTS.md exception
  2026-12-22).
- Re-run applies to failed and cancelled tasks (default of question 3 kept).
- Tree spend for the budget gauge needs a new sum over the tree's runs.

Read by the plan this way (revision 2, not user decisions; correct if
wrong):

- "One Tasks tab" means one per workspace, as every app-drawn tab lives in a
  workspace; it lists every root in the ledger.
- Message is offered only while a task is `running`, as the mockup's action
  matrix shows; the engine refuses `starting` too.
- The re-run states default includes `finished_unreported` (open question 9
  covers the phone).

User confirmed (2026-12-22): one Tasks tab per workspace; Message is offered
only for `Running` tasks (engine and UI). Remaining open questions 4-10 take
their defaults.

P5.T4 (web, after P5.T1; parallel with P5.T2/T3): files `crates/ofa/assets/remote/{tasks.js,tasks.css,index.html,app.js}`, `crates/ofa/src/remote/assets.rs` (+ a test topic file), `docs/` PWA section. Done: assets test green, `python3 scripts/check-i18n.py` clean, page works against a running app. Difficulty: UI on an existing pattern; severity: critical (remote surface acting on agents). Worker opus medium; reviewer opus high + advisor.
