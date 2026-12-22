# Task profiles: choosing the claude-swap profile of a supervisor and its sub-agents

Status: PLAN ONLY, not approved for execution. Revision 1 (2026-12-22),
self-reviewed once. Work starts after the task-actions phases it shares files
with (docs/plans/2026-12-22-task-actions.md, P3 to P5; see "Phases").
Path: full

Line numbers below were read on the working tree of 2026-12-22 (HEAD
36c1cf19 plus the uncommitted task-actions P1, P2, P4.T1 and P4.T2 work).
Re-read each one on the base the task starts from.

## Goal and scope

User request (2026-12-22): "thêm tính năng chọn profile cho agent,
subagent". Today `tasks/launch.rs::profile` (lines 289-317) picks the least
used enabled claude-swap profile for every Claude agent on this computer,
and nobody can choose. This plan lets the user, and within bounds the
supervisor, choose.

1. **Start dialog** (desktop, phone form, web): the supervisor's profile
   (Auto or a named profile) and the tree's allowed profile list.
2. **`ofa task spawn --profile NAME`** (and MCP `task_spawn` `profile`): a
   sub-agent asks for a profile.
3. **Allowed list with automatic spread.** The root stores an allowed
   profile list. A sub-agent without `--profile` gets the least used profile
   inside the list. A `--profile` outside the list waits for the user's
   approval, as a kind outside `allowed_kinds` does. An empty list means any
   enabled profile, which is today's behaviour.
4. **Approve and re-run** take an optional profile choice.
5. **Change the profile of a running agent.** Claude Code cannot change its
   account in place, so OFA stops the task's own agent and starts Claude
   again in the same pane and worktree under the new profile, resuming the
   same conversation. The computer confirms it.
6. **Show** each task's asked and actual profile in the Tasks tab, the phone,
   the web page, `ofa task list`/`show` and MCP `task_list`/`task_show`.

Rules kept from `docs/multi-agent.md` ("Profile Claude (claude-swap)",
lines 791-813) and `claude_swap.rs` (lines 8-11):

- OFA reads only profile names, the `disabled` list and the usage cache. It
  never opens a profile file or `.credentials.json`. Getting a session ready
  stays claude-swap's own work (`claude_swap::prepare`, `session.rs:34`).
- Profiles apply only to Claude agents on this computer. Other kinds and SSH
  hosts ignore the profile, and the reply says so.

Not in scope (not planned):

- Switching profiles automatically when an account hits its rate limit.
- Profiles for other AIs, SSH hosts, WSL or cloud.
- A per-role default profile in `[tasks.roles]` or `[tasks]` config. The
  start dialog and the draft cover it; add one if asked.
- Changing a profile from an agent. Only the user changes a running agent's
  profile.
- Any change to Herdr or claude-swap.

## How it works, by example

Start dialog on the computer, kind Claude, local session:

- "Supervisor profile": `Auto` (default) or one enabled profile, each shown
  with its 5-hour and 7-day use from the usage cache.
- "Profiles sub-agents may use": chips, one per enabled profile. None picked
  reads "Any enabled profile".
- The user picks `Supervisor profile: work` and allows `work`, `alt`.

Root #1 starts under `work`. Its supervisor runs:

- `ofa task spawn --role code "…"`: no profile asked. OFA picks the least
  used of `work` and `alt`, skipping profiles held by a running task or
  picked in the last 30 minutes, then any of the two. The reply is
  `{"id":2,"state":"running","profile":"alt",…}`.
- `ofa task spawn --profile spare "…"`: `spare` is enabled but not in the
  list. The task waits: `{"id":3,"state":"awaiting_approval","reason":"profile_not_allowed"}`.
  The approval card reads "Claude profile spare is not allowed for this
  tree", with "Approve" and "Approve as…" (a profile picker).
- `ofa task spawn --profile nosuch "…"` is refused at once with exit 2:
  "claude-swap has no enabled profile nosuch; this tree allows: work, alt".
- `ofa task spawn --kind codex --profile alt "…"` starts Codex without a
  profile. The reply carries
  `"warning":"--profile applies only to Claude agents on this computer; ignored"`.

Task detail of #2 (running, local, Claude): `Profile: alt (picked)` and a
`Change profile` button. The dialog shows the current profile, a picker,
and the text "Stops this agent's current step and starts Claude again in
the same pane under the new profile, resuming the same conversation. Files
in its worktree stay." Its button reads "Restart under work". After the
switch, the timeline shows `Agent profile changed: alt → work (resumed)`.

Phone: the new-task form gets the same two fields. The approval sheet and
the Re-run confirm sheet get a profile dropdown. "Change profile" on the
phone opens the computer's dialog (`{"asked": true}`), as worktree cleanup
does.

## Data model

### Migration step 9 (`ledger/migrate.rs`)

Append a new step after step 8 (lines 183-190). Never edit steps 7 or 8.
`SCHEMA_VERSION` follows from `STEPS.len()`.

```sql
-- 8 → 9: Claude profiles. A root lists the claude-swap profiles its tree
-- may use without approval (empty: any enabled one); a task keeps the
-- profile it asked for (NULL: picked for it) and the one its agent runs
-- under (NULL: none, as for other AIs and other hosts).
ALTER TABLE task_limits ADD COLUMN allowed_profiles TEXT NOT NULL DEFAULT '[]';
ALTER TABLE tasks ADD COLUMN profile TEXT;
ALTER TABLE tasks ADD COLUMN launch_profile TEXT;
```

Two columns per task, because they differ: a re-run copies the asked
`profile` (so an auto pick stays an auto pick), while the detail and the
spread need the profile the agent actually got.

### Types (`ledger/tasks.rs`, 911 lines today)

That file has room for about 89 lines. The new store functions go in a new
`ledger/tasks/profiles.rs` (`impl Store`, as `controls.rs` and `approve.rs`
do), so `tasks.rs` only gains the fields.

- `Limits` (line 203): add `allowed_profiles: Vec<String>` after
  `allowed_kinds`, with a doc line: "Claude profiles sub-agents may use
  without approval; empty allows any enabled one." **Its meaning is the
  inverse of `allowed_kinds`, where empty allows none.** Every `Limits {`
  literal gains the field: `tasks/model.rs:82` (`default_limits`, empty),
  `remote/tasks.rs:257`, `control/server/tasks.rs` (`limits`, line 353),
  `orchestrator/view/tasks/start.rs`, `ledger/tasks.rs` (`read_limits`,
  line 816), and the tests that `grep -rln 'Limits {' crates/ofa/src`
  lists under `ledger/`, `tasks/`, `orchestrator/view/tests/`,
  `control/*/tasks/tests.rs` and `remote/tests/tasks.rs` (the other hits,
  under `checkpoint/`, `cleanup/`, `cost/`, `teleport/` and others, are
  other types named `Limits`).
- `NewTask` (line 216): add `profile: Option<String>`. Set in
  `tasks/start.rs`, `tasks/spawn.rs:59`, `tasks/retry.rs:59` and tests.
- `Task` (line 261): add `profile: Option<String>` and
  `launch_profile: Option<String>`. Update `task_from_row` and the `SELECT`
  column list.
- `Launch` (line 231): add `profile: Option<String>`, written by
  `set_launch` (line 559) to `launch_profile` with the same
  `COALESCE(?, launch_profile)` as the other columns, and bounded in
  `check_launch`.
- `Reason` (`stored!`, lines 151-167): add
  `ProfileNotAllowed = "profile_not_allowed"`. It is stored text; a build
  without step 9 cannot open the database.
- `check_new` (line 734) adds `("profile", task.profile.as_deref())` to
  `bounded_names`, and also refuses a name that fails
  `crate::company::valid_name` (`company/tuning.rs:116`: 1-64 bytes, ASCII
  letters, digits, `-`, `_`, `.`, not starting with `-` or `.`), the check
  `claude_swap::profiles` applies to the names it lists (`usage.rs:51`).
  The name later goes into a path and a shell line, so the ledger is the
  lowest sink that holds the rule.
- `kinds_json` (line 763) becomes `names_json(column, names)` and
  serves both lists. `insert_root` (line 336) and `set_limits`
  (`controls.rs:61`) write `allowed_profiles` with the same
  `bounded_names` and `MAX_TEXT_BYTES` checks as `allowed_kinds`, at most
  64 names (`claude_swap::usage::MAX_PROFILES`, `usage.rs:12`; make it
  `pub(crate)`).

### Placement (`ledger/tasks/place.rs`)

`place` (line 43) gains `profile: Option<&str>`. After the kind check (line
59) and before `max_total`:

```rust
if let Some(profile) = profile
    && !limits.allowed_profiles.is_empty()
    && !limits.allowed_profiles.iter().any(|allowed| allowed == profile)
{
    return waiting(Reason::ProfileNotAllowed);
}
```

Names compare exactly: claude-swap names are files, and two names that
differ only in case are two profiles. `insert_child` (line 446) passes
`task.profile.as_deref()`. `insert` (line 84) writes the `profile` column.

`approve_waiting` (`approve.rs:20`) does not call `place`, so approval
already lifts this check, as it lifts kinds and depth. It gains a
`profile: ProfileChange` argument (`Keep` or `Set(Option<String>)`, a new
enum next to `ReasonChange`) and writes it in the same IMMEDIATE
transaction, after the state check, with the `check_new` name rule.

### Store API (new `ledger/tasks/profiles.rs`)

- `profiles_in_use() -> Result<Vec<String>>`: `SELECT DISTINCT
  launch_profile FROM tasks WHERE launch_profile IS NOT NULL AND state IN
  ('starting', 'running')`, across all roots. It makes the spread survive a
  restart, which `claude_swap::recent` (memory only, `recent.rs:1-4`) does
  not.
- `set_profile(id, asked: Option<&str>, launched: &str, terminal: Option<&str>, now) -> Result<bool>`:
  used only by the switch. Writes `profile`, `launch_profile` and
  `terminal` on a `running` row; `false` on any other state.
- `Limits::raises` (`controls.rs:143`) also returns true when
  the profile list widens: some to none (empty means any), or a name added
  to a non-empty list. New `Limits::widens_profiles(&self, old) -> bool`
  returns just that part, for the phone's refusal.

## Logic (`crates/ofa/src/tasks/`)

### `profiles.rs` (new): the pick, moved out of `launch.rs`

```rust
/// What the user or an agent asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProfilePick {
    Auto,
    Named(String),
}

/// Checks a named profile at the boundary: a valid name, listed by
/// claude-swap, not disabled. Reads names and the disabled list only.
pub(crate) fn check_named(home: Option<&Path>, name: &str) -> Result<()>;

/// The profile task `task` starts under, or `None` for other AIs, other
/// hosts, or no claude-swap.
pub(super) fn pick(env: &Env<'_>, store: &Store, host: &Host, task: &Task)
    -> Result<Option<(String, PathBuf)>>;
```

`pick` replaces `launch.rs::profile` (lines 289-317), keeping its body's
order (`least_used`, `find_swap_js`, `prepare`, then `assigned`):

1. Not local, not Claude, or `env.home` is `None`: `Ok(None)`, as today.
2. `task.profile` is `Some(name)`: that profile must be listed and enabled,
   else `Error::ProfileUnavailable { name }`. It is not replaced by another:
   the task asked for it, and approval may have allowed it.
3. Else, the candidates are the enabled profiles, kept to the root's
   `allowed_profiles` when that list is not empty. The skip list is
   `claude_swap::busy()` plus `store.profiles_in_use()`.
   `least_used(candidates, skip)`, else `least_used(candidates, &[])`.
4. No candidate:
   - empty list: `Ok(None)`, today's behaviour (Claude starts on the
     default account);
   - non-empty list: `Error::NoAllowedProfile { root }`. Never fall back to
     the default account when the user limited the accounts.
5. `prepare` the session, then `assigned(name)` right after the pick
   succeeds, before anything starts (`pick-then-release`: `launch.rs:242-245`
   keeps releasing it when the start fails).

### `launch.rs`

- Line 121: `let picked = profiles::pick(env, store, host, task)?;`.
- Lines 146-156: the `TaskLaunch` record gains
  `profile: picked.as_ref().map(|(name, _)| name.clone())`.
- `fn profile` (lines 289-317) is deleted.

`tasks/tests/profile.rs` (92 lines) keeps passing unchanged. The new cases go
in a new topic file `tasks/tests/profiles.rs`.

### `spawn.rs`

- `SpawnRequest` (line 14) gains `profile: Option<String>` (sorted field).
- After `model::resolve` (line 52): when `profile` is `Some` and the
  resolved kind is Claude and the parent's `host` is `None`, call
  `check_named` (refusals `UnknownProfile { name, allowed }` and
  `ProfileDisabled { name }`; `allowed` is the root's list, names only).
  When the kind is not Claude or the parent is on a host, drop it and set
  `Spawned.warning` to "--profile applies only to Claude agents on this
  computer; ignored".
- `NewTask.profile` is the checked name. `place` sends an out-of-list name
  to approval.
- `Spawned` (line 26) gains `profile: Option<String>` (the
  `launch_profile` once started, else the asked one) and
  `warning: Option<String>`, both `skip_serializing_if = "Option::is_none"`.
- The `TaskSpawned` timeline payload gains `"profile"`.

### `start.rs`

`StartRequest` (line 18) gains `profile: Option<ProfilePick>`; `None` and
`Auto` both store `NewTask.profile = None`. `Named` is checked with
`check_named` before `insert_root`. A Named profile outside the root's own
`allowed_profiles` is allowed: the user picked both in the same dialog.
The dialog says so under the picker ("The supervisor may use a profile its
sub-agents may not").

### `approve.rs` and `retry.rs`

- `approve(env, id, profile: Option<ProfilePick>)`: `None` keeps the asked
  profile. `Some(Auto)` clears it; `Some(Named)` is checked and set. Both
  go through `ProfileChange::Set` in `approve_waiting`. The user's choice is
  not held to the list: approval lifts it.
- `retry(env, id, profile: Option<ProfilePick>)`: `None` copies the
  original's asked profile. A choice replaces it. The re-run lands through
  `place`, so a name outside the list waits for approval, inside the
  exception "inside the limits the user confirmed; beyond a limit it waits
  for approval".

Every caller passes `None` until its UI task lands: `control/server/tasks.rs`,
`remote/tasks/run.rs` and the Tasks view.

### `switch.rs` (new): changing a running agent's profile

`switch_profile(env, id, pick: ProfilePick) -> Result<Switched>`, called
only from the computer's confirm dialog. It blocks, off the UI thread.

Facts it rests on (checked 2026-12-22):

- `claude --help`: `-c, --continue` continues the most recent conversation
  in the current directory; `-r, --resume [value]` resumes by session id.
- claude-swap's profiles share one `projects` folder by symlink
  (`claude_session/config_dir.rs:2-3`), so a transcript written under one
  profile is found by `--resume` under another. No copy is needed, unlike
  `teleport/sessions.rs::claude` across hosts. `docs/cli.md:147` says
  "when profiles share", so sharing is not guaranteed: step 6 checks it.
- `herdr agent get <pane>` answers `agent.agent_session` as
  `{"agent":"claude","kind":"id","value":"<uuid>"}` (live run), the call
  `report::own_agent` (`report.rs:179`) already makes.
- `herdr agent start` needs the pane at its interactive shell prompt.
- `claude_session::launches::record` (`launches.rs:50-69`) drops an older
  record of the same socket and pane before it adds the new one, so a
  second start in the same pane replaces the profile the Claude session
  drawer shows.

Not checked, so decided by spike R0.T1 before R3: which keys make Claude
Code exit to the shell (today's `stop` only interrupts, `report.rs:142`);
what `herdr agent get` answers for the pane after that exit; whether
`--resume <id>` finds the transcript under another profile's
`CLAUDE_CONFIG_DIR`; and whether the pane's `terminal_id` changes across
the restart. The steps below use the spike's answers; where the plan
guesses, it says so.

Steps, in order. Any refusal before step 8 leaves the agent running as it
was.

1. Read the task. Refuse unless it is `Running` (`NotOpen`), has a `pane`
   (`NotLaunched`), runs on this computer (`OnHost`), and is Claude
   (`NotClaude`).
2. Resolve the new profile. `Named` goes through `check_named`. `Auto` runs
   step 3 of `pick` with the current `launch_profile` added to the skip
   list. The same profile as `launch_profile` gives `SameProfile`. A name
   outside the tree's list is allowed (the user confirms it; the dialog
   says so).
3. Take the in-process fence: `Switching::begin(id)`, a guard over a
   `static Mutex<HashSet<i64>>` that the guard's `Drop` clears. A second
   switch of the same task gets `SwitchInProgress`.
4. Prove the agent with one `herdr agent get` (`own_agent`, refactored to
   return the parsed answer too). Not its own agent: `NotOwnAgent`. Keep
   `agent_session.value` when its agent is `claude`, its kind is `id`, and
   it passes `AgentKind::Claude`'s id check (`teleport/launch.rs:186`,
   `valid_id`, private today: make it `pub(crate)`; add
   `teleport/launch.rs` to R3.T1's files).
5. `prepare` the new profile and `assigned(new)`. A failure here stops
   before the agent is touched.
6. Check, without reading it, that the conversation is reachable from the
   new profile: `<new session dir>/projects/<claude_project_dir(worktree)>/<id>.jsonl`
   is a file (`teleport/launch.rs:561`, `claude_project_dir`). Without a
   session id, the same folder must hold some `.jsonl`. Missing gives
   `ConversationNotShared` and `released(new)`; the agent is untouched.
7. Re-read the task: still `Running`, same `pane` and `terminal`. Else
   `Superseded` and `released(new)`. A task that reported meanwhile is
   never restarted.
8. Stop the agent with the keys the spike chose (guess: `esc`, then
   `ctrl+c` twice), then poll `herdr agent get` every 500 ms for at most
   15 s until it answers what the spike recorded for an exited agent
   (guess: `agent_not_found`). A pane still running its agent gives
   `StopFailed`; the agent keeps running under its old profile;
   `released(new)`.
9. Start again through the shared start sequence (below) with
   `CLAUDE_CONFIG_DIR` of the new profile and agent arguments
   `--resume <id>` when step 4 found one, else `--continue` (the worktree
   is the task's own, so its newest conversation is the task's), plus the
   task's `--model` and `--effort`.
10. Send one fixed line with `herdr agent prompt`: "OFA restarted you under
   another Claude profile. Continue the task where you left off." Without
   it the resumed agent sits idle, and the watcher would end the task
   `finished_unreported` after 60 s (`RUNNING_GRACE`, `watch.rs`).
11. `store.set_profile(id, asked, new, terminal)` records the new profile
   and the terminal id `herdr agent get` answers after the start (the
   launch takes it from the pane at worktree creation,
   `worktree_agent.rs:68`, before `agent start`; whether it changes across
   a restart is the spike's). The stop and message paths check it.
   `launches::record` runs inside the shared start, as `remember_profile`
   does today. The old profile's hold is not released: `released` drops the
   newest hold on a name, which may be another agent's, and
   `profiles_in_use` already stops counting this task under the old name.
   Timeline `TaskProfileChanged` with actor `user` and
   `{"from", "to", "resumed": "id" | "continue"}`.
12. If step 9 fails, try once to start the old profile the same way (its
    session already exists, so no `prepare`), and `released(new)`. The
    error is `SwitchFailed { restored: bool }`. When both fail, the pane
    is left at its shell. Once the fence drops, the watcher sees no agent
    and ends the task `finished_unreported` after its grace, which the
    user can re-run.
13. If `set_profile` returns `false` (the task was cancelled meanwhile),
    send `ctrl+c` twice to the new agent and return `Superseded`.

The shared start sequence: factor lines 83-113 of
`orchestrator/actions/worktree_agent.rs` (export `CLAUDE_CONFIG_DIR`,
`herdr agent start … -- <flags>`, `remember_profile`) into
`pub(crate) fn start_agent(host, target, pane, terminal, kind, name, config_dir, flags: &[&str], cancelled) -> Result<()>`
in the same file. `launch` then calls it with today's flags, with no change
in behaviour. The switch passes its resume flags. That file has 123 lines.

The fence covers every path that types into a task's pane:

- The watcher: in `tasks/watch.rs`, where the pass reads the open tasks
  (around line 361), it leaves out the tasks `Switching::active()` names
  before calling `plan`. `plan` stays pure. Their timers drop out through
  `timers.retain`, so each one starts a fresh grace after the switch.
  `known` keeps them, so their children's checks still see them open.
- The wake: `wake::deliver` (called at `watch.rs:382`) holds a notice for
  a switching parent, as it holds notices for a busy agent; it goes out on
  a later pass.
- The user's message (`tasks/message.rs`) refuses a switching task with
  `SwitchInProgress`.
- Cancel (`tasks/cancel.rs`) still goes through; step 13 handles it.

Limits of the fence: it lives in memory. If the app quits during a switch,
the task stays `running` with its old `launch_profile`. If the agent was
stopped, the watcher ends it `finished_unreported` after its grace. Write
this in a comment next to the fence, per the pick-then-release rule.

### Errors (`tasks/error.rs`)

New variants, inside the keep-sorted block (lines 8-111): `ConversationNotShared`, `NoAllowedProfile`,
`NotClaude`, `OnHost`, `ProfileDisabled`, `ProfileUnavailable`,
`SameProfile`, `StopFailed`, `SwitchFailed`, `SwitchInProgress`,
`UnknownProfile`. Reuse `NotOwnAgent`, `NotOpen`, `NotLaunched` and
`Superseded` where they exist. If task-actions has already added an
`OnHost` variant, reuse it. `UnknownProfile` and `ProfileDisabled` join
the invalid-argument arm of `refusal` with `InvalidModel` and `Kind`
(`control/server/tasks.rs:537-540`), which gives exit 2. Each new variant gets a `refusal` arm in
`control/server/tasks.rs:534` and a `response` arm in `remote/tasks.rs:273`.

## Command line and MCP

- `ofa task spawn --profile NAME` (`cli/control/task.rs:76-79`, beside
  `--kind`). The value is parsed as text and checked by the engine.
  `TaskOp::Spawn` (`control/protocol/tasks.rs:47`) gains `profile`
  (optional, sorted).
- `ofa task start --profile NAME|auto` and
  `--limits allowed_profiles=a,b` fill the draft the dialog opens with:
  `StartDraft` (line 90) gains `profile`, `LimitsDraft` (line 109) gains
  `allowed_profiles`, and `TaskStartPrefill` (`start.rs:22`) gains both.
  The dialog still confirms. The server's `limits` (line 353) and
  `prefill` (line 300) copy them; names are checked with
  `company::valid_name` there and with `check_named` at submit.
- MCP `task_spawn` (`mcp/tools/tasks.rs:94`) gains `profile` with the
  description "A claude-swap profile name for a Claude sub-agent on this
  computer. Absent: the least used profile the tree allows. Outside the
  tree's list it waits for the user's approval."
- `ofa task list`/`show` and `task_list`/`task_show` add `profile` and
  `launch_profile` per task and `allowed_profiles` in a root's limits.
  Names only: no email, no usage.
- No command changes a running agent's profile. It stops an agent, so it
  opens the computer's dialog only, and an agent changing accounts would
  change its own authority.
- `PROTOCOL_VERSION`: these change request and reply shapes. Bump to
  "current `PROTOCOL_VERSION` + 1, taken at landing time" with a new doc
  line, never editing an older line. If this lands in the same pull
  request as task-actions P3.T1, both share that one bump. Today it is 10
  (`control/protocol.rs:31`).
- Docs: `docs/cli.md` (the `--profile` flag, the `profile_not_allowed`
  reason, the `warning` field), `skills/ofa-browser/SKILL.md` (the flag in
  the command table; the `name` stays), and `docs/multi-agent.md` (the
  section at lines 791-813 gains "Profile trong cây task": the allowed
  list, auto spread, approval, and the change dialog).

## Desktop UI (`orchestrator/view/tasks*.rs`)

- `Loaded` (`orchestrator/view/tasks.rs:41`) gains
  `profiles: Vec<ProfileRow>` (`name`, `disabled`, `five_hour`,
  `seven_day`), read by the background read that fills `Loaded`, through
  `claude_swap::profiles(home)`. Empty when claude-swap is absent; every
  profile control is then hidden.
- New `orchestrator/view/tasks/profiles.rs`: the profile picker (Auto +
  enabled profiles with their use, disabled ones shown greyed and not
  selectable) and the allowed-list chips. One component, used by the four
  places below. Colours and ink as `start.rs`'s kind chips.
- Start dialog (`start.rs`, 531 lines): a "Claude profile" row under the
  kind, shown only when the kind is Claude and the target is local; the
  chips "Profiles sub-agents may use" under the allowed kinds, with the
  help line "None picked: any enabled profile".
- Edit limits dialog (task-actions P4.T5's `tasks/limits.rs`): the same
  chips. A widened list is a raise: it appears in the change list, for
  example `profiles: work, alt → any`.
- Approval card: when the reason is `profile_not_allowed`, the label from
  `reason_label` (`tree.rs:127`, "Claude profile not allowed"), and an
  "Approve as…" picker beside Approve.
- Re-run: an "as…" picker beside the Re-run button, default "Same as
  before".
- Task detail (`render/detail.rs`): a `Profile` fact (`alt (picked)` or
  `work (asked)`; `asked spare, waiting` before launch) and a
  `Change profile` button for a running local Claude task. The dialog
  (new `orchestrator/view/tasks/switch.rs`) runs `switch_profile` on the
  background executor, shows a spinner, and reports the outcome line.
  `open_task_profile_by_id` opens it for the phone's ask.
- Strings in `i18n/vi/tasks.tsv`; the timeline label in
  `i18n/vi/integrations.tsv`.

## Phone

### Routes (`remote/tasks.rs`, `remote/tasks/run.rs`)

| Route | Body | Change |
|---|---|---|
| `POST /api/tasks` (start) | `"profile"` (name or `"auto"`) and `limits.allowed_profiles` | parsed in `new_root`/`limits` (line 214), at most 64 names, each `company::valid_name`; unknown or disabled names give 400 |
| `POST /api/tasks/{id}/approve` | optional `{"profile": name|"auto"}` | passed to `approve` |
| `POST /api/tasks/{id}/retry` | optional `{"profile": …}` | passed to `retry` |
| `POST /api/tasks/{id}/limits` | `allowed_profiles` optional in both `was` and `limits` | **a missing key means "the stored list"**, so an older app's edit never widens the list to any; a widening gives 403 `profiles_on_computer` |
| `POST /api/tasks/{id}/profile` | `{}` | `TaskAsk(Ask::Profile)` opens the computer's dialog; `{"asked": true}`; 409 `no_window`, `window_busy`, `not_open`, `not_claude`, `on_host` |
| `GET /api/tasks` | — | `defaults` (line 442) gains `"profiles": [{"name","disabled","five_hour","seven_day"}]`; `summary` (line 342) gains `profile` and `launch_profile` |

All sit behind the token and `terminal_gate`, as the other task routes. No
email leaves through these routes.

Which actions the phone may confirm, under AGENTS.md:

- Start with a profile and a list: yes, part of the new-task form the user
  already confirms (exception 2026-12-21).
- Approve with a profile: yes, approval is already the phone's.
- Re-run with a profile: yes, inside the 2026-12-22 exception; outside the
  list it waits for approval.
- Narrowing the list: yes, at once.
- Widening the list: no. 403 `profiles_on_computer`, as kinds are
  (open question 2).
- Changing a running agent's profile: no. The computer confirms
  (open question 1).

### Android

- `Models.kt`: `AgentTask.profile`, `launchProfile`; limits
  `allowedProfiles`; defaults `profiles`.
- `Api.kt`: `approveTask`, `retryTask` take `profile: String?`;
  `askTaskProfile(id)`.
- `AgentTasks.kt` `NewAgentTaskSheet` (line 274): the supervisor profile
  dropdown and allowed chips; the reason label for `profile_not_allowed`
  (beside line 76).
- `AgentTaskDetail.kt`: the profile line; "Approve as" and "Re-run as"
  dropdowns; "Change profile on computer".
- The limits sheet from task-actions P5.T3 (`AgentTaskLimitsSheet.kt`):
  chips that only remove.
- Strings in `values/strings.xml` and `values-vi/strings.xml`.

### Web (`crates/ofa/assets/remote/tasks.js`, from task-actions P5.T4)

The same fields and dropdowns as Android, set with `textContent`; no new
route; "Change profile" asks the computer.

## Risks

- **Stopping an agent mid-step.** A switch interrupts a running tool call.
  Mitigations: the computer confirms, the dialog says so, only the task's
  own agent (kind and terminal) is stopped, the worktree is never touched,
  and a failed start tries the old profile once.
- **Resume picks the wrong conversation.** `--continue` takes the newest
  conversation of the worktree. Only the task's agent works there, and
  Herdr's session id is used first.
- **Silent default account.** With a non-empty list and no usable profile,
  the launch fails instead of starting on the default account.
- **Token overwrite.** `prepare` keeps an existing session's credentials
  (`session.rs:41`), so two agents on one profile still share one live
  token. Unchanged by this plan.
- **Old clients.** A missing `allowed_profiles` in a limits edit keeps the
  stored list. A missing `profile` keeps today's auto pick.
- **Watcher race.** The fence keeps the watcher off a switching task, and
  the prompt in step 8 keeps a resumed agent from looking idle.
- **Memory-only state.** The fence and `recent` holds are lost on restart;
  `profiles_in_use` covers the spread.
- **Merge hotspots:** `control/protocol.rs` (`PROTOCOL_VERSION` and its doc
  lines), `tasks::Error` and `TimelineKind` (keep-sorted), `Reason`,
  `i18n/vi/tasks.tsv`, `docs/cli.md`, the skill, and every `Limits {`
  literal.
- **File limits.** `ledger/tasks.rs` 911 (fields only; functions go to
  `profiles.rs`), `tasks/launch.rs` 317 (shrinks), `start.rs` 531 (picker in
  its own file), `control/server/tasks.rs` 561, `remote/tasks.rs` 457.
  Every task's done-criteria include `just check-file-size`.
- **Windows.** Nothing is platform gated. The switch uses `herdr` and a
  POSIX shell `export`, as the launch does today. Not verified on Windows.

## Testing

Each task writes its failing test first.

- **Ledger** (`ledger/tests/tasks/profiles.rs`, new):
  - migration 8 → 9 on a version-8 file with rows;
  - `place`: empty list and any name start; a listed name starts; an
    unlisted name waits with `profile_not_allowed`; `None` with a list
    starts;
  - `approve_waiting` with `ProfileChange::Set` writes the name, and with
    `Keep` leaves it;
  - `check_new` refuses `../x`, `-x`, a 65-byte name;
  - `profiles_in_use` lists only starting and running tasks;
  - `set_profile` refuses a non-running row;
  - `Limits::raises` and `widens_profiles` tables (some → none is a raise;
    none → some is not).
- **Engine** (`tasks/tests/profiles.rs` and `tasks/tests/switch.rs`, new,
  with the fake `herdr` and fixture profiles of `tests/profile.rs`):
  - auto pick stays inside the list, skips in-use and held profiles, and
    falls back inside the list;
  - a named profile that is gone fails the launch with
    `ProfileUnavailable` and releases its hold;
  - a non-empty list with every profile disabled gives `NoAllowedProfile`
    and no `agent start` call;
  - spawn: unknown and disabled names refused; `--profile` with Codex and
    with an SSH parent gives the warning and stores NULL;
  - re-run copies the asked profile; approve as a name sets it;
  - switch: the call order (`agent get`, `pane run export …`,
    `agent start … -- --resume <id>`, `agent prompt`), `--continue` without
    a session id, refusals before any key is sent (including a missing
    shared transcript and a task that reported after `prepare`), the old
    profile tried after a failed start, a cancelled task's new agent
    stopped, the second concurrent switch refused, a switching task left
    out of the watcher's pass, its parent's notice held by the wake, and a
    message to it refused;
  - a failed switch keeps an earlier agent's hold on the new profile, and
    the old profile's holds are untouched.
- **Control** (`control/*/tasks/tests.rs`, `cli/tests/task_commands.rs`):
  `--profile` parsing and help, list/show fields, the draft fields, the
  protocol doc line.
- **Remote** (`remote/tests/task_profiles.rs`, new): the body bounds, the
  missing-key rule for limits, 403 `profiles_on_computer` on a widening,
  `/profile` answers `asked` and is behind `terminal_gate`, and no `email`
  key in any `/api/tasks` answer.
- **Desktop** (`orchestrator/view/tests/task_profiles.rs`, new, headless):
  the start dialog hides the row for Codex and remote targets, the chips'
  wording, the approval card's "Approve as", the limits dialog's raise
  line, the switch dialog's text.
- **Android**: model parsing and the reason label.
- **Smoke** (once, at the end, with the task-actions smoke):
  `just test-live <herdr>` with two fixture profiles: start a tree with a
  one-profile list, spawn without and with an out-of-list `--profile`,
  approve as the listed one, then switch a running stub agent and check
  the pane runs it again with the new `CLAUDE_CONFIG_DIR`.
- **Gates**: `just format`, `just ci`, `just lint-linux`,
  `just lint-windows`, Android `compileDebugKotlin` and `testDebugUnitTest`.
  Native check: the start dialog with many profiles and long names, light
  and dark, and a real switch of a real Claude agent with two real
  claude-swap accounts (it resumes the conversation, and `ofa claude`
  shows the new profile).

## Open questions (each with a default)

1. **Phone confirm for changing a running agent's profile.** Default: the
   computer confirms; the phone only opens that dialog. If the user wants
   the phone to confirm, add to AGENTS.md: "Exception (user decision
   2026-12-22): the phone may confirm restarting a running agent task
   under another claude-swap profile of this computer, which stops its
   current step and resumes its conversation; its worktree is kept."
2. **Phone widening the allowed profile list.** Default: refused (403
   `profiles_on_computer`); narrowing is allowed. Proposed exception if
   wanted: "the phone may confirm adding claude-swap profiles to the
   allowed list of a running agent task tree."
3. **User picks outside the list** (start, approve, switch). Default:
   allowed, with a hint line, because the user is the authority and
   approval already lifts kinds. Alternative: only listed profiles.
4. **No usable profile in a non-empty list.** Default: the launch fails
   with `NoAllowedProfile` and the task can be re-run. Alternative: start
   on the default account, or wait for approval.
5. **Resume method.** Default: `--resume <id>` from Herdr, else
   `--continue`, then the fixed "continue" line. Alternative: a fresh
   start with the task prompt and a handoff note, as teleport does; it
   loses the conversation.
6. **Spread across trees.** Default: skip profiles held by any running task
   in the ledger, then the 30-minute holds. Alternative: only within the
   same tree.
7. **The supervisor's Auto pick.** Default: also kept to the allowed list.
   Alternative: any enabled profile.
8. **Rate-limit auto switch.** Not planned; a later plan could call
   `switch_profile` when the usage cache shows 100 %.

## Phases

Severity and models follow feature-workflow (`.claude/skills/feature-workflow`):
"critical" means on-disk data or deletion, system access, background
processes or IPC, or shared callers; a critical task's worker is opus high
and its reviewer opus high plus the advisor. Error texts of `tasks::Error`
are English only (none is in `i18n/vi/*.tsv`), so new variants add no tsv
rows.

Base: take `git stash create` of the working tree at the start of R1 and
record the sha here. A task's diff is `git diff <base> -- <its files>`.

### Order and the task-actions dependency

Of task-actions, P1, P2, P4.T1 and P4.T2 are in the working tree. P3,
P4.T3 to P4.T6 and P5 are not. This plan's R1 edits `remote/tasks.rs`,
`control/server/tasks.rs` and `orchestrator/view/tasks/tree.rs`, which
task-actions P5.T1, P3.T1 and P4.T3 edit. So R1 starts only after
task-actions P3.T1, P4.T6 and P5.T1 have landed. R4.T2 edits the docs
task-actions P3.T2 edits, so it waits for P3.T2. R0 may run at any time. It may run alongside
task-actions P5.T2 to P5.T4 (Kotlin and web), which share no file with R1
to R4.

```
R0 (spike, any time) ─────────────────────┐
task-actions P3.T1 + P4.T6 + P5.T1        │
  → R1 → R2 ──────────────────────────────┴→ R3 ─┬─ R4 (CLI; R4.T2 after task-actions P3.T2)
                  └─ R5.T1 → R5.T2 → R6.T1 ─┬─ R6.T2 (Android; after task-actions P5.T3)
                                            └─ R6.T3 (web; after task-actions P5.T4)
  all → R7
```

Write-sets of tasks that run at the same time are disjoint: R4 edits
`control/*`, `cli/*`, `mcp/*` and docs; R5 edits `orchestrator/view/*` and
`i18n/vi/tasks.tsv`; R6.T2 edits `android/` only; R6.T3 edits
`crates/ofa/assets/remote/` only. R4 and R6.T1 touch the refusal and
response arms only if R3 left one out; any such fix goes back to R3.

### R0: spike on a real Claude (decides steps 6 to 11 of the switch)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| R0.T1 | none (notes go into this plan's switch section, dated) | In a throwaway Herdr pane on a scratch worktree, with two claude-swap profiles: start `claude` under profile A, send a prompt, read `herdr agent get`; try `esc` + `ctrl+c` twice (and `/exit` if that fails), record the keys that return to the shell and what `agent get` answers then; export profile B's session dir and run `claude --resume <id>`; record whether the conversation is there, whether the pane's `terminal_id` changed, and whether `projects` is a symlink in both session dirs. Never open a profile file or `.credentials.json` | the switch section names the keys, the exited answer, the terminal rule and the resume result, each dated; every "guess" in steps 6-11 is replaced | lookup on a live system | normal | opus medium | opus high |

### R1: ledger (critical)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| R1.T1 | `ledger/migrate.rs`, `ledger/tasks.rs` (fields, `Reason`, `check_new`, `check_launch`, `set_launch`, `names_json`, `read_limits`, `insert_root`), `ledger/tasks/place.rs`, `ledger/tasks/controls.rs` (`set_limits`, `raises`, `widens_profiles`), `ledger/tasks/approve.rs` (`ProfileChange`), new `ledger/tasks/profiles.rs`, `ledger.rs` (re-exports), `claude_swap/usage.rs` (`MAX_PROFILES` visibility), `ledger/tests/tasks.rs` (mod line), new `ledger/tests/tasks/profiles.rs`; `orchestrator/view/tasks/tree.rs` (`reason_label`) + vi row in `i18n/vi/tasks.tsv`; every `Limits {`/`NewTask {`/`Launch {` literal (`grep -rn 'Limits {\|NewTask {\|Launch {' crates/ofa/src`, the task-related hits only); the remote `reason` label table if task-actions P5.T1 added one | step 9, the fields, placement, approval's `ProfileChange` (its caller `tasks/approve.rs:23` passes `Keep`), `profiles_in_use`, `set_profile`, the raise rules. In `remote/tasks.rs`, the limits edit route already applies the missing-key rule (the stored `allowed_profiles` fills both `was` and `limits`), so no build between R1 and R6.T1 lets a phone edit widen a list to any | `cargo build -p ofa --all-targets`; `cargo test -p ofa ledger:: tasks::` green; `just check-file-size` | logic, on-disk data | critical | opus high | opus high + advisor |

### R2: pick, spawn, start, approve, re-run (critical)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| R2.T1 | new `tasks/profiles.rs`, `tasks/launch.rs`, `tasks/spawn.rs`, `tasks/start.rs`, `tasks/approve.rs`, `tasks/retry.rs`, `tasks.rs` (mod, re-exports), `tasks/error.rs`, `control/server/tasks.rs` (`refusal` arms), `remote/tasks.rs` (`response` arms), `remote/tasks/run.rs` (`None` at the approve call, line 59, and at the retry call task-actions P5.T1 adds), `orchestrator/view/tasks.rs` (`None` at the approve call, line 472, and at the retry call task-actions P4.T4 adds), `tasks/tests.rs` (mod line), new `tasks/tests/profiles.rs` | the pick with the list, spread and no silent fallback; `--profile` checks and the warning; the start, approve and re-run choices | `cargo test -p ofa tasks:: ledger::` green; `tasks/tests/profile.rs` unchanged and green | logic, launch | critical | opus high | opus high + advisor |

### R3: switch (critical)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| R3.T1 | new `tasks/switch.rs`, `tasks/report.rs` (`own_agent` returns the answer), `teleport/launch.rs` (`valid_id` to `pub(crate)`), `tasks/wake.rs` (hold for a switching parent), `tasks/message.rs` (refuse a switching task), `tasks/watch.rs` (fence filter), `orchestrator/actions/worktree_agent.rs` (`start_agent`), `tasks.rs`, `tasks/error.rs` and its two arm sites, `ledger/timeline.rs` (`TaskProfileChanged` + label) and its vi row in `i18n/vi/integrations.tsv`, `tasks/tests.rs` (mod line), new `tasks/tests/switch.rs` | steps 1-13 as R0 settled them; the fence on the watcher, wake and message; the shared start sequence with no change to dispatch; the watcher fence | `cargo test -p ofa tasks:: orchestrator::` green; the fake `herdr` sees the order of calls; existing dispatch tests unchanged | process control, IPC, shared callers | critical | opus high | opus high + advisor |

### R4: command line, MCP and docs (after R3; alongside R5)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| R4.T1 | `control/protocol.rs` (bump + new doc line), `control/protocol/tasks.rs`, `control/client/tasks.rs`, `control/client/help.rs`, `cli/control/task.rs`, `control/server/tasks.rs` (spawn, draft and `limits` pass-through), `mcp/tools/tasks.rs`, tests in `control/*/tasks/tests.rs`, `cli/tests/task_commands.rs`, `mcp/tests/tool_table.rs` if the schema is listed | `--profile` on spawn and start, `allowed_profiles` in drafts, list/show fields, MCP `profile`, one protocol bump at landing | `cargo test -p ofa control:: cli:: mcp::` green | pattern, IPC | critical | opus high | opus high + advisor |
| R4.T2 | `docs/cli.md`, `skills/ofa-browser/SKILL.md`, `docs/multi-agent.md` | the flag, the reason, the warning, the change dialog, the list rules | `git diff --check`; commands and paths reviewed | docs | normal | sonnet medium | opus medium |

### R5: desktop UI (after R3 and task-actions P4.T5/P4.T6; T1 then T2)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| R5.T1 | new `orchestrator/view/tasks/profiles.rs`, `orchestrator/view/tasks.rs` (`Loaded.profiles` and its read), `orchestrator/view/tasks/start.rs`, `orchestrator/view/tasks/limits.rs`, `i18n/vi/tasks.tsv`, `orchestrator/view/tests.rs` (mod line), new `orchestrator/view/tests/task_profiles.rs` | the picker and chips; the start dialog rows; the limits dialog chips and raise line | headless tests green; `just check-i18n` 0 problems; `just check-file-size` | UI | normal | opus medium | opus high |
| R5.T2 | `orchestrator/view/tasks/render/detail.rs`, `orchestrator/view/tasks/render.rs` (approval card), new `orchestrator/view/tasks/switch.rs`, `orchestrator/view/tasks.rs` (acts, `open_task_profile_by_id`, approve/retry with a pick), `i18n/vi/tasks.tsv`, `orchestrator/view/tests/task_profiles.rs` | profile fact, Approve as, Re-run as, the Change profile dialog | headless tests green; `just check-i18n` 0 problems | UI + agent restart trigger | critical | opus high | opus high + advisor |

### R6: phone and web (R6.T1 after R5.T2)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| R6.T1 | `remote/tasks.rs`, `remote/tasks/run.rs`, `remote/pump.rs` (`Ask::Profile`), `remote/tests.rs` (mod line), new `remote/tests/task_profiles.rs` | the route table; the missing-key rule; 403 `profiles_on_computer`; no email | `cargo test -p ofa remote::` green, including the gate test with the terminal off and on | pattern, security | critical | opus high | opus high + advisor |
| R6.T2 | `Models.kt`, `Api.kt`, `AgentTasks.kt`, `AgentTaskDetail.kt`, `AgentTaskLimitsSheet.kt`, `values/strings.xml`, `values-vi/strings.xml`, tests under `android/app/src/test/.../remote/` | the form fields, dropdowns, the profile line, the computer ask | `./gradlew compileDebugKotlin testDebugUnitTest` green | UI, pattern | normal | sonnet medium | opus medium |
| R6.T3 | `crates/ofa/assets/remote/tasks.js`, `tasks.css`, `crates/ofa/src/remote/assets.rs` tests if the file list changes | the same on the web page | assets test green; `python3 scripts/check-i18n.py` clean; the page works against a running app | UI on a pattern | critical | opus high | opus high + advisor |

### R7: smoke and gates

Run the smoke from Testing once, together with task-actions P6 if they
land close together. Then run every gate and the final advisor review.
Report the native checks that were not run.

## Decisions (user, 2026-12-22)

- Choose the profile in the Start dialog (desktop, phone form, web): the
  supervisor's profile and the tree's allowed list.
- `ofa task spawn --profile NAME` for a sub-agent.
- Choose a profile when approving or re-running a task.
- Change the profile of a running agent by stopping it and starting it
  again in the same worktree under the new profile; confirmed, own agent
  only, worktree kept.
- The root stores an allowed list. A sub-agent without `--profile` gets
  the least used profile inside it. A `--profile` outside it waits for
  approval. An empty list means any enabled profile.
- Never read profile files: names, the disabled list and the usage cache
  only.
- Only Claude on this computer; other kinds and hosts ignore the profile
  with a clear message.
- Without claude-swap (no profiles, or no `swap.js` for a profile that
  never logged in) agents run on the account Claude Code already uses.
  The Start dialog and phone/web forms hide the profile fields then.
  Already in code: `tasks/launch.rs` maps `claude_swap::Error::NotInstalled`
  to "no profile", tested in `tasks/tests/profile.rs`. `pick` must keep it.
  An explicit `--profile NAME` there is still refused, never silently
  run on another account.

- Open questions 1 and 2 resolved (user, 2026-12-22): the phone may
  confirm changing a running agent's profile, and may widen the allowed
  list (folded into the "raising limits" exception). Both are in
  AGENTS.md. Drop `profiles_on_computer`; the phone's switch route
  confirms there instead of opening the computer's dialog.
- Run by subagents per the phase table, after task-actions P3 to P5.

Read by the plan this way (not user decisions; correct if wrong):

- The supervisor's own profile may be outside the tree's list (open
  question 3).
- An unknown or disabled `--profile` is refused at once rather than sent to
  approval, since approval could not start it.
- No command line for changing a running agent's profile. A precedent
  exists (`ofa task cancel` opens the computer's dialog,
  `control/server/tasks.rs:173`); add one the same way if asked.
- "Approve as" on the phone may pick a profile outside the list, as phone
  approval already lifts the kind limit.
- The supervisor's Auto pick is kept to the list (open question 7).
