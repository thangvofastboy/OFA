# Agent dispatch hub: a supervisor agent that plans, delegates and collects reports

Status: plan reviewed 2026-12-21 (3 advisor rounds); AGENTS.md exception approved; board/gates/review deferred to release 2
Path: full

## Goal and scope

Make OFA a hub where one task (for example "build feature A") is given to a
supervisor agent. The supervisor writes a plan, then starts sub-agents of any
provider Herdr can launch (Claude, Codex, Gemini, ...), each for one step: plan,
design, code, review. Each sub-agent reports back. The supervisor receives the
reports, decides the next step, and finally reports to the user. Desktop and
phone ship together.

Decisions taken with the user (2026-12-21):

- The supervisor is an agent in a Herdr pane, not a fixed pipeline. OFA stores
  the task tree, enforces limits, and wakes the parent when a child finishes.
- A sub-agent starts without asking while the root task's limits hold
  (concurrency, total count, allowed kinds, depth, budget). Beyond a limit the
  request waits for the user's approval on the desktop or the phone.
- Every sub-agent gets its own worktree and branch, as dispatch does today. The
  supervisor merges what it keeps. Branch base: a child starts from the
  spawning agent's branch HEAD at spawn time; a child spawned with
  `--after ID` starts from task ID's branch HEAD when ID reports, as handoff
  already does (`autopilot/execute.rs:189` sets `request.base`). Only committed
  work is carried; the child prompt says so, and `ofa task report` refuses
  (with a message) while the reporter's worktree has uncommitted changes,
  unless `--allow-dirty`.
- The phone gets the task tree, task detail with reports, approvals, a new-task
  form and notifications in the same release.

Not in scope: a fixed TOML pipeline, cost tracking for providers OFA cannot
measure today (only Claude and Codex have spend), automatic merging of child
branches, changes to Herdr itself, changes to agent-launcher's shared
`state.sqlite3` schema.

## How it works, by example

The user, on the desktop (new-task dialog) or on the phone (new-task form), or
from a shell:

```
ofa task start "Add CSV export to the reports page" --repo . --kind claude --model opus
```

OFA creates root task `T1` (state `running`), starts a Claude Opus agent in a
new worktree with the supervisor prompt (task goal, limits, role table, the
`ofa task` commands), and records the agent's host, workspace and pane on
`T1`.

The supervisor, in its pane, after planning:

```
ofa task spawn --role design "Design the export button and dialog; commit docs/design/csv-export.md"
# -> {"id":2,"state":"running","branch":"ofa/t2-design",...}
ofa task spawn --role code --after 2 "Implement CSV export per docs/design/csv-export.md"
# -> {"id":3,"state":"queued","after":2,...}   (ids come from the JSON, never guessed)
```

`--role design` resolves through `[tasks.roles]` in OFA's config
(`design = "codex"`, `code = "claude:sonnet"`, `review = "claude:opus"`), and
`--kind`/`--model` override it. Each spawn prints JSON with the child id, state
(`running` or `awaiting_approval`), branch and pane. `--after 2` makes task 3
wait in state `queued` until task 2 has reported.

A sub-agent, when done:

```
ofa task report --status done "Design written to docs/design/csv-export.md on branch ofa/t2-design; 2 open questions: ..."
```

OFA stores the report (at most 16 KiB of UTF-8), marks the child `done`, and
types one fixed line into the parent's pane through `herdr agent prompt`. The
line carries only the id and the state, never report text, because a report is
untrusted input from another agent:

```
[ofa task 2 done] Read the report with: ofa task show 2
```

Delivery is exactly once per child state change: the state change is a ledger
compare-and-set (`UPDATE ... WHERE state = old`), and only the writer that wins
types the line. A parent blocked in `ofa task wait` gets the result as the
command's output instead, and the typed line is skipped for it (the ledger
marks the notice delivered). Typing reuses the per-pair rate limit of
`agent_message.rs`.

If a child's agent goes Idle/Done without reporting, OFA marks it
`finished_unreported` after a grace period (60 s) and wakes the parent the
same way, so a supervisor never waits forever. A child in state `failed`,
`cancelled` or `finished_unreported` also wakes the parent.

The supervisor finishes with `ofa task report --status done "..."` on the root
task. OFA notifies the user (desktop toast, phone notification).

Over a limit:

```
$ ofa task spawn --kind gemini "..."     # gemini not in allowed kinds
{"id":5,"state":"awaiting_approval","reason":"kind_not_allowed"}
```

The desktop Tasks view and the phone show an approval card; approve starts the
agent, deny marks it `denied` and wakes the parent.

## Data model (OFA's ledger, `crates/ofa/src/ledger/`)

Migration step 6->7 in `ledger/migrate.rs` (built in P1.T2, revised after
review; the step is unreleased, so it was edited in place):

- `tasks`: `id INTEGER PRIMARY KEY AUTOINCREMENT` (a pruned id never returns,
  since timeline entries key on `task-<id>`), `root_id`, `parent_id`, `repo`,
  `title`, `prompt`, `role`, `kind`, `model`, `effort`, `state`, `after_id`,
  `host`, `session`, `workspace`, `pane`, `agent_name`, `worktree`, `branch`,
  `report`, `report_status`, `reason`, `notice_delivered`, `depth`,
  `terminal` (the agent's Herdr terminal id), `created_at`, `started_at` (first start only), `updated_at` (ms). Indexes on
  `root_id`, `parent_id`, `state`, `(pane, host, session)`. `host`/`session`
  follow what `orchestrator::place` gives a target: `host` `None` is this
  machine, whose default session is `None` (as `HerdrSession` records it);
  an SSH host always names its session, `"default"` for the default one.
  A caller's `None` or `"default"` session is read the same way.
- `task_limits`: `root_id`, `max_running` (3), `max_total` (12),
  `max_depth` (2), `allowed_kinds` (JSON), `budget_micro_usd INTEGER`,
  `company TEXT` (the slug the root was authorized under; every task of the
  tree gets that company's push guard).

Store API (`ledger/tasks.rs`): `insert_root`, `insert_child` (one IMMEDIATE
transaction; refuses `after` that is the parent or an ancestor), `promote_queued`
(queued -> starting atomically with the `max_running` count; `transition`
refuses queued -> starting/running), `transition(id, from: &[TaskState], to,
ReasonChange)`, `set_report(id, from: &[TaskState], ..)`, `set_launch` (refuses
terminal rows), `mark_notice_delivered`, lookups incl.
`task_by_pane(host, session, pane)` and `undelivered(parent)`, and
`Task::agent_kind()` / `Task::effort_level()` typed parses. A child counts
toward `max_total` once it started or while queued. Names are bounded to 512
bytes, paths to 4096, title/prompt/report to 16 KiB. Prune deletes only trees
with every task terminal and unchanged for 90 days.

States (one enum `TaskState`, parsed at the boundary): `queued`,
`awaiting_approval`, `starting`, `running`, `done`, `failed`,
`finished_unreported`, `cancelled`, `denied`. Terminal states are never
rewritten.

Timeline kinds added: `task_spawned`, `task_reported`, `task_approved`,
`task_denied`.

Retention: root tasks in a terminal state older than 90 days are pruned with
their children inside the same transaction as a new root insert (bounded).

## Logic (`crates/ofa/src/tasks/`, new module)

- `model.rs`: `Task`, `TaskState`, `Limits`, `Role` resolution from config.
- `spawn.rs`: `spawn(caller_pane, request) -> Spawned`: checks caller
  identity (pane of a `running` task), depth, limits, allowed kinds, and
  inserts the row in one `BEGIN IMMEDIATE` transaction; within limits it calls
  the split launch function (see Launch path) on a worker thread.
- `report.rs`: `report(caller, status, text)`: bounded, stores, wakes parent.
- `watch.rs`: one worker-side watcher fed by the agent-status changes the app
  already observes (same source as `autopilot/runner.rs:342` `activity()`):
  running child that turns Idle/Done without report starts the grace timer;
  child terminal state wakes the parent; a `queued` task whose `after_id`
  reported is started; `max_running` frees a slot and starts the next queued.
- `wake.rs`: types the bounded one-line notice into the parent's pane via
  `herdr agent prompt` (existing `Host` helpers), never more than one notice
  per child state change.
- Errors: `tasks::Error` (`thiserror`), one `#[error(transparent)] Tasks` in
  the crate root `Error`.

Launch path (checked in code 2026-12-21): `orchestrator::Action::Dispatch`
goes through `perform()` (`orchestrator/actions.rs:230`), which needs a
`policy::Grant`, writes a `runs` row into agent-launcher's shared
`state.sqlite3`, and needs an `ItemKey` whose `Provider` is only `Github` or
`Linear` (`orchestrator/model.rs:12`). A `task` provider would put rows in the
shared database that agent-launcher cannot parse. So tasks do NOT go through
`perform()`/`dispatch()` and write nothing to `state.sqlite3`. Instead the
worktree-and-agent steps of `launch()` (`orchestrator/actions.rs:810`:
`herdr worktree create`, optional `CLAUDE_CONFIG_DIR`, `herdr agent start`,
`herdr agent prompt`) are split into a function that takes
explicit inputs (host, workspace, branch, base, kind, model, effort, prompt,
profile dir) and returns the pane, with no `Run` or `Store`. `dispatch()` calls
it unchanged in behaviour; `tasks::spawn` calls it too. Task runs are tracked
only in OFA's ledger (`tasks.pane`, `tasks.host`, `tasks.workspace`).

`launch()` today (`orchestrator/actions.rs:810`) interleaves the herdr calls
with `store.update_run` after the worktree is created. The split takes a
`FnOnce(&WorktreeCreated) -> Result<()>` for that step: `dispatch()` passes a
closure that updates its `Run`/`Store` exactly as now; tasks pass one that
records host, workspace, worktree and pane in the ledger. Refactor first, with
`dispatch()` tests green, before any task code.

Done in P1.T1 (`orchestrator/actions/worktree_agent.rs`, `Launch` input struct,
which also takes the `ConnectTarget` for `remember_profile`). Notes for P2:
the split never removes the worktree; a caller whose launch fails after the
hook ran removes it (`herdr worktree remove --workspace <id> --force`), as
`dispatch()` does, so `tasks::spawn` records the workspace id in its hook and
cleans up itself. `orchestrator::actions` is private: P2.T1 adds
`pub(crate) use actions::worktree_agent::{Launch, launch};` and widens
`actions::agent_name` to `pub(crate)` together with its first caller (an
unused re-export fails `unused_imports`). Rejected review note: no test for
the `remember_profile` record path; it is unchanged from before the split and
had no test then either.

What `perform()` does that task agents get or go without in release 1:

| `perform()`/`dispatch()` step | Task agents in release 1 |
|---|---|
| `guard::install_for_dispatch` (worktree guard hooks) | Yes: `tasks::spawn` calls it with `RunRef { run: "task-<id>", .. }` |
| claude-swap profile and model/effort tuning (`actions/tune.rs`) | Yes for Claude: role table gives kind/model/effort; the profile comes from `claude_swap::prepare` as tune does |
| `RunMeta` + timeline in the ledger | Timeline entries keyed `task-<id>`; no `RunMeta` row |
| Cost attribution | Claude/Codex spend found by worktree path, as the cost scan already maps transcripts to paths; `budget_usd` counts only that, and the UI says so |
| Orchestrator board, gates, review, phone agent views | Not on the board, no gates/review in release 1. They are ordinary Herdr agents, so the phone's agent list, terminal and chat show them as today |

Authorization: the `ofa task start` dialog (or the phone form) is the user's
confirmation. At start, `policy::authorize(context, &Actor::User,
Intent::Dispatch)` (exists, `policy/model.rs:112`) runs once against the
company (`Company::default()`, used by `company/load.rs:104`, when none is
configured), so repo rules and the dispatch matrix still apply. A
spawn is then authorized by task scope: the caller's `HERDR_PANE_ID` must be
the pane of a task in state `running` under that root, and the request must
fit the root's limits. The limit check and the insert run in one
`BEGIN IMMEDIATE` transaction, so two concurrent spawns cannot both take the
last slot. Over-limit requests go to `awaiting_approval`, which only the user
resolves (desktop or phone). The user's approval lifts `max_running`,
`max_depth` and the allowed kinds for that one task, so an approved task may
start with every running slot taken; only `max_total` still holds, and with
it used up the request stays waiting with reason `max_total`.

AGENTS.md exception (needs the user's explicit approval before code lands,
added as a dated line like the 2026-11-29 one): "Sub-agents started by
`ofa task spawn` inside the limits the user confirmed in the `ofa task start`
dialog (or the phone's new-task form) start without a further dialog; beyond a
limit the request waits for the user's approval."

Child prompt framing (`tasks/prompt.rs`): every child, whatever its provider,
gets a fixed footer: its task id, its role, "commit your work on this branch",
and the exact `ofa task report --status done|failed "..."` command, so Codex
or Gemini learn the protocol from the prompt alone. MCP tools are an extra for
agents that load them.

Edge states, so a supervisor never deadlocks:

- An `--after` dependency that ends `failed`, `cancelled`, `denied` or
  `finished_unreported`: the dependent task becomes `cancelled` with reason
  `dependency_failed`, and the parent is notified.
- The parent's pane is gone or its agent is disconnected when a child
  finishes: the notice stays undelivered in the ledger; `ofa task wait` and
  `ofa task list` return it, and the desktop and phone show the root as
  "supervisor gone" with a cancel action.
- `ofa task report --status done` on a task with children not yet terminal is
  refused with the list of open children, unless `--cancel-children`.
  `--status failed` always cancels the open subtree, so nothing is left
  running under a failed task. The report and the subtree's cancellation
  commit in one `BEGIN IMMEDIATE` transaction; the cancelled agents are
  stopped after it.
  Cancelling a task (dialog on desktop, confirm sheet on phone) cancels its
  open children and stops their agents the way `Action::Stop` does.
- The dirty-worktree refusal applies to `--status done` only; `failed` always
  goes through.

Delivery timing: `ofa task wait` returns at once with every terminal child
whose notice is not yet delivered. A typed notice is held until the parent's
agent is Idle or Done, never Blocked, so it never lands mid-generation; how
`herdr agent prompt` treats a Working agent differs by kind and is not relied
on.

Watcher placement: one app-level worker (not per window, not tied to an open
view) owns the watcher. At startup it rebuilds grace timers from the ledger
(`running` tasks whose agent is already Idle/Done get a fresh grace period).

## Command line and MCP

`control/protocol` requests, `control/server/tasks.rs` handlers,
`control/client` parsing, `--help`, `--json`/`--window` as every command:

- `ofa task start GOAL [--repo P] [--kind K] [--model M] [--limit k=v ...]`:
  always opens the app's confirm dialog, like `fan-out`. The dialog shows the
  goal, the supervisor, the role table and every limit; confirming it is the
  user's one approval for all spawns that stay inside those limits.
- `ofa task spawn [--role R] [--kind K] [--model M] [--effort E] [--after ID] PROMPT`
- `ofa task report [--status done|failed] TEXT` (or `--file PATH`, read and
  bounded by the CLI)
- `ofa task list [--root ID]`, `ofa task show ID`, `ofa task wait [--any|ID]`
  (bounded wait, reuse `ofa wait` machinery), `ofa task cancel ID`
  (dialog when it stops a running agent).

MCP tools (same table as `mcp/tools`): `task_spawn`, `task_report`,
`task_list`, `task_show`, `task_wait`.

Docs: `docs/cli.md`, and the skill table plus description in
`skills/ofa-browser/SKILL.md` (keep its `name`).

## Desktop UI

- Orchestrator gets a Tasks view: tree of root tasks and children, each row
  with state chip, provider/model, role, branch, elapsed time; detail pane with
  prompt and report; approval cards for `awaiting_approval`; cancel button
  with confirm. New-task dialog (goal, repo, supervisor kind/model, limits).
- All strings through `tr()` with vi rows.

## Phone

- Remote routes, all behind the token and `terminal_gate` (reads included:
  prompts and reports are as private as the terminal): `GET /api/tasks`,
  `GET /api/tasks/{id}`, `POST /api/tasks` (new root; the phone form shows the
  same limits as the desktop dialog and confirming it is the approval),
  `POST /api/tasks/{id}/approve|deny|cancel`. Bounded bodies and lists.
- Android: an "Agent tasks" section in `TasksTab.kt` (new files
  `AgentTasks.kt`, `AgentTaskDetail.kt`): tree list, detail with report
  (markdown via existing ChatMarkdown), approve/deny, cancel, new-task sheet.
  Notifications for approval needed and root done through the existing
  notice pipeline (`notices`, `NotificationActions.kt`), with approve/deny
  actions.

## Risks

- Prompt injection between agents: a child's report is untrusted text. Only a
  fixed notice with id and state is typed; the parent reads the report through
  `ofa task show`, which prints it fenced as data.
- Runaway spawning: limits are enforced in the lowest sink (`spawn`), not only
  in the CLI. Depth limit stops recursion. Unit test calls the sink directly.
- Cost: no spend for providers other than Claude/Codex; the budget limit only
  counts what the ledger can measure and says so in the UI.
- agent-launcher's shared DB: tasks live only in OFA's ledger.
- Windows: `herdr` CLI paths and worktrees as today; not verified on Windows.
- Merge conflicts with parallel PRs: new module and new files; root `Error`
  and `Request` enums get one sorted line each.

## Testing

- Ledger: migration from the current version, state transitions, terminal
  states never rewritten, pruning bound.
- Launch split: existing `dispatch()` tests unchanged and green.
- Tasks: limits (each limit, depth), concurrent spawns racing for the last
  slot, queued `--after`, dependency failure, report refused with open
  children, dirty worktree only blocks `done`,
  grace timer with explicit `Instant`s, wake text sanitizing, approve/deny.
- Control/MCP: parsing, help, JSON output, refusal outside a task pane.
- Remote: routes, gates (403 with terminal off), bounds.
- Android: parsing, tree building, state labels (unit tests).
- Smoke (run once at the end): `ofa task start` in a sandboxed Herdr with
  `just test-live` binary, supervisor spawn of a fake agent kind, report, wake.
- Gates: `just format`, `just ci`, `just lint-linux`, `just lint-windows`,
  Android `compileDebugKotlin` + `testDebugUnitTest`.

## Open questions (with defaults)

1. Supervisor prompt template text: default a built-in template in
   `tasks/prompt.rs`, overridable by a file in the repo
   (`.ofa/supervisor.md`).
2. Default role table: `plan = claude:opus`, `design = codex`,
   `code = claude:sonnet`, `review = claude:opus`, editable in Settings.
3. Should `ofa task start` typed in the user's own shell (not an agent pane)
   skip the dialog? Default: no, always the dialog, matching `fan-out`.

## Phases

Each phase builds, passes `just ci`, and could merge alone. Severity per
feature-workflow: "critical" = touches on-disk user data, process launch/IPC,
or shared callers.

### P1: data and launch refactor

Note: the ledger is at migration step 6 after the 2026-12-21 audit fix DB-2, so
the tasks tables are the next step. Base is a `git stash create` snapshot of
the working tree (uncommitted audit fixes included); a task's diff is
`git diff <base> -- <its files>`.

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P1.T1 (Base: f00b7d5be11b; reviewed round 1, done) | `orchestrator/actions.rs` (+ new `orchestrator/actions/worktree_agent.rs`) | Split `launch()` into a run-free function taking explicit inputs and a `FnMut(&WorktreeCreated)` hook; `dispatch()` keeps behaviour | existing `orchestrator::` tests green, no behaviour diff | logic, shared caller | critical | opus high | opus high + advisor |
| P1.T2 (Base: f00b7d5be11b; 3 review rounds, done) | `ledger/migrate.rs`, new `ledger/tasks.rs`, `ledger/tests/tasks.rs` | `tasks` + `task_limits` tables, `TaskState`, CAS state change, IMMEDIATE limit-check insert, retention | `cargo test -p ofa ledger::` green incl. migration from current version | logic, on-disk data | critical | opus high | opus high + advisor |

P1.T1 and P1.T2 touch different files: parallel.

### P2: task engine

Carried from the P1.T2 review (must be handled in P2):

- Approval of an `awaiting_approval` child goes through the user path only and
  re-checks `max_total` before `transition(.., Starting)`; when the total is
  full the request stays waiting with reason `max_total`.
- The watcher cancels queued children whose `after` task ended failed, denied,
  cancelled or finished_unreported (`dependency_failed`), and when a root ends
  it cancels the root's still queued or awaiting-approval children, so the
  tree becomes terminal and can be pruned.
- `ledger::tasks` is gated with `expect(dead_code)` in `ledger.rs`; P2.T1
  removes the gate and adds the re-exports with the first caller.

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P2.T1 (Base: 635925855a52; 3 review rounds, done) | new `tasks/{mod,model,prompt,spawn,report}.rs`, `error.rs` (one line), `config` role table | spawn (identity, limits, launch via P1.T1, guard install, claude-swap), report (bounds, dirty check on done, open children), child prompt footer, roles from `[tasks.roles]` | `cargo test -p ofa tasks::` green | new logic | critical | opus high | opus high + advisor |
| P2.T2 (round-3 fixes in; review 3 pending) | new `tasks/{watch,wake}.rs`, app worker wiring | app-level watcher: grace timer, dependency start/cancel, slot release, exactly-once notice held until parent Idle, rebuild at startup, `agent_message` rate limit reuse | deterministic tests with explicit Instants green | new logic, background IPC | critical | opus high | opus high + advisor |

P2.T2 depends on P2.T1 (sequential).

Decisions taken in P2.T2:

- The watcher never ends a root on its own, idle, gone or stuck starting: it
  may be waiting on the user. A gone root keeps its notices owed and its
  children running; P4 shows it as "supervisor gone" with a cancel action.
  Children end `finished_unreported` after 60 s idle with no open child and
  no notice owed, or 60 s gone.
- A pane counts as the task's agent only while it shows the task's own
  kind, whatever its status. No agent or another kind reads as gone; another kind
  also means the pane id was reused, so no notice or stop keys go there. An
  own-kind agent with status `unknown` reads as there: a starting task is
  adopted after the grace, a running one is not ended, and notices still go
  only on Idle/Done. A gap of more than 2 x the pass interval (20 s) between
  sightings restarts a grace timer, and so does a sleep: a pass whose wall
  clock moved on more than its `Instant` plus that bound restarts every
  timer (Linux's monotonic `Instant` does not count a suspend). Known limit:
  passes held up past the bound every time (steadily 25 s apart) restart
  the graces each pass, so nothing ends until passes come closer again; each
  `herdr` call a pass makes (notice, stop) gives up after 10 s of silence to
  keep passes short. A pass only claims a queued task's start; its launch
  runs on a thread of its own, one at a time, and a pass promotes nothing
  while one is in flight.
  The task records its agent's `terminal_id` at launch; `stop` asks
  `herdr agent get` first and sends keys only to its own kind in its own
  terminal (kind only for rows without a terminal). Notices check kind only:
  the snapshot carries no terminal id per agent.
- A starting task whose agent is up after the 5 min starting grace (the app
  quit mid-launch) is moved to running. A starting sub-task with no agent
  then fails with reason `launch_lost`; an orphan is cancelled with reason
  `parent_ended`. Every task the watcher ends gets a `task_ended` timeline
  entry.
- A local connection whose socket `HERDR_SOCKET_PATH` or
  `HERDR_CLIENT_SOCKET_PATH` overrides (as in an app started from a Herdr
  pane) is not observed: its session is unknown, so its tasks are not
  judged.
- Notices carry no report text (reports are untrusted): id, role, state and
  the `ofa task show <id>` hint, typed with `herdr agent prompt` only while
  the parent is Idle or Done, never Blocked.
- Own-kind `unknown` reads as live on purpose, a deviation from the general
  rule that a watcher acts only on proven liveness. It is the conservative
  side here: `unknown` never stops an agent or ends a task, it only lets a
  starting task be adopted as running, which leaves its agent and worktree
  alone.
- A handed-off launch is cancelled at `LAUNCH_DEADLINE`, 30 s before the
  starting grace (more than one 10 s pass interval plus the time a cancelled
  `herdr` call takes to give up). So a hung launch cancels and cleans up
  before a pass takes it for lost or adopts its agent. A launch that fails
  writes `task_ended` only when it moved the task from `starting` to
  `failed` itself; a cancelled launch whose task was adopted meanwhile
  keeps its worktree (its claude-swap profile is released, a known limit).
  A launch whose ledger connection or thread cannot start fails its task
  at once, from the pass, rather than waiting for the grace.

### P3: command line and MCP

Carried from the P2.T1 review: `orchestrator::target_at` turns a recorded
local session into `ConnectTarget::Session { development: false }`, so a task
in a development daemon's session is reached through the normal one. It is
pre-existing and left as is; P3.T1 should decide it when it builds callers.

Also carried from the P2.T1 review, for P3 to settle:

- A local root started on an explicit `Session { name: "default" }` is
  recorded with session `None`, so it reads back as `ConnectTarget::Local`,
  which follows `HERDR_SESSION` and the socket environment overrides. The
  P3 wiring must pin the session a task was started on rather than
  re-resolve it through those overrides.
- Task worktrees are not in `store.worktrees()`, so `guard::pass` does not
  retry or refresh a task's push guard and `ofa guard status` does not list
  it. P3 decides whether tasks join that list or get their own pass.
- Descendants cancelled with their parent keep `notice_delivered = 0`; the
  P2.T2 watcher delivers their notices.
- `ofa task wait` must take `wake::DELIVERING` before it marks notices
  delivered, so it and the watcher never both hand out one notice.

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P3.T1 | `control/protocol*`, new `control/server/tasks.rs`, `control/client` + help, `cli/control*` | `ofa task start` (dialog), `spawn`, `report`, `list`, `show`, `wait`, `cancel`; `--json`/`--window` | `cargo test -p ofa control:: cli::` green | pattern | critical (IPC) | opus medium | opus high + advisor |
| P3.T2 | `mcp/tools/*` | `task_spawn`, `task_report`, `task_list`, `task_show`, `task_wait` in the one table | `cargo test -p ofa mcp::` green | pattern | normal | sonnet medium | opus medium |
| P3.T3 | `docs/cli.md`, `skills/ofa-browser/SKILL.md`, `docs/multi-agent.md` | document commands; skill table + description | `git diff --check`, links/paths reviewed | docs | normal | sonnet medium | opus medium |

P3.T2 and P3.T3 parallel after P3.T1.

Decisions taken in P3.T1 (control protocol 9, `control/server/tasks.rs`):

- Session pin: the app identifies a caller by the endpoint whose daemon
  socket is the caller's, and pins that endpoint's target before it is
  placed (`pin`): `Local` with the app's `HERDR_SESSION` set becomes
  `Session { name }`, so it is recorded with that name; `Local` with
  `HERDR_SOCKET_PATH` or `HERDR_CLIENT_SOCKET_PATH` set is refused, as the
  watcher cannot see its session either; development sessions, sockets and
  WSL are refused. A recorded `None` session therefore always meant `Local`
  in an app without those variables, and `target_at` reads it back the same.
- `target_at` stays `development: false`: no task is ever recorded on a
  development session (`pin` refuses it, and `start`'s `host_for` would
  too), so a recorded local session is always a release one.
- Guard pass: task worktrees get the push guard at launch only
  (`install_for_dispatch`); `guard::pass` does not retry or refresh it and
  `ofa guard status` does not list them in release 1. Joining them needs a
  ledger read of task worktrees in `guard::runs`, outside P3.
- `list` and `show` read the ledger in the calling process, as `timeline`
  does; `list` carries no prompt or report, `show` prints the report behind
  `| ` with a note that it is data.
- `start` switches the window to the caller's workspace (`tabs::open_there`,
  as `ofa orchestrator` does), opens the orchestrator of that workspace or
  of the open workspace whose Git common directory `--repo` names, and calls
  P4.T1's `OrchestratorView::open_task_start` with a `TaskStartPrefill`:
  the checked goal, the supervisor (`plan` role without `--kind`) and only
  the limits given. It answers `asked`; nothing starts until Start. `pin`
  still refuses up front the sessions tasks cannot run on. Open for P4.T1:
  the dialog submits `self.request.target` unpinned (a `Local` with the
  app's `HERDR_SESSION` set is recorded as session `None`), and it has no
  effort, so `start --effort` is refused rather than dropped.
- `cancel` opens the Tasks view's confirm through
  `OrchestratorView::ask_cancel_task_by_id`, which reads a task the panel
  has not loaded from the ledger on the background executor first, and
  answers `asked` once the confirm is open: `not_found` for an unknown id,
  `failed` for a task that already ended, and `window_busy` while another
  dialog is open in the orchestrator. Nothing is cancelled until the user
  confirms.
- `wait` polls the ledger once a second on a command thread, through
  `tasks::Caller::take_notices` (in `tasks/wake.rs`, the only engine edit):
  it finds the caller's open task by pane, refuses an id that is not its
  sub-task, holds `wake::DELIVERING`, and marks each ended sub-task's notice
  delivered before returning it, so the watcher never types it. The parked
  request gets `WAIT_GRACE_SECONDS` (5 s) more than the poll, which is
  capped at `MAX_WAIT_SECONDS` less that grace, so the answer beats the
  expiry. Once the request is answered, expired, or its client left, the
  thread sees its slot dropped and marks nothing more; a client killed
  between the mark and the read loses those notices (as a crash between
  typing and marking can type one twice). None ended in time is an empty
  `ended` reply, exit 4.
- The `mod tasks` lint gate in `main.rs` stays, with `unused_imports` now an
  `allow`: `spawn`, `report`, `Caller` and `take_notices` are used only by
  the Unix-only control server, and `tasks::Started` has no user outside the
  engine. `Store::undelivered` lost its `expect(dead_code)`.
- MCP (P3.T2): `task_list` and `task_show` read; `task_spawn`,
  `task_report` (text only, never a file) and `task_wait` (absent id =
  any; `wait_seconds` defaults to 0, a check, so a client that gives up
  sooner than the app does not lose notices it never read) act. `wait ID`
  for a sub-task whose notice was already delivered answers it at once. No tool starts or cancels a task.

### P4: desktop UI

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P4.T1 | new `orchestrator/view/tasks*.rs`, `i18n/vi/*.tsv` | Tasks view (tree, detail, approval cards, cancel confirm), start dialog showing limits and role table | headless layout tests green, `check-i18n` 0 problems | UI, many files | normal | opus medium | opus high |

### P5: phone

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P5.T1 | new `remote/tasks.rs` + route lines, `remote/tests/tasks.rs` | routes behind token + `terminal_gate`, bounded; approval/new-task; notices for approval-needed and root-done | `cargo test -p ofa remote::` green, 403 with terminal off | pattern, security | critical | opus high | opus high + advisor |
| P5.T2 | new `AgentTasks.kt`, `AgentTaskDetail.kt`, `TasksTab.kt` entry, `Api.kt`/`Models.kt` additions, `NotificationActions.kt` | tree list, detail with report (ChatMarkdown), approve/deny/cancel, new-task sheet with limits, notification actions | gradle compile + unit tests green | UI, pattern | normal | sonnet medium | opus medium |

P5.T1 before P5.T2.

Smoke precondition for P6 (from the P2 reviews): start OFA outside any Herdr
pane. With `HERDR_SOCKET_PATH` or `HERDR_CLIENT_SOCKET_PATH` set, the watcher
treats local tasks as unknown, so nothing times out and no parent notice is
typed; the report-back flow would look broken.

Sequencing with the cleanup plan (2026-12-21-cleanup-wider-scan.md): both
touch `control/protocol.rs` (`PROTOCOL_VERSION`), `control/client`,
`docs/cli.md` and the skill. Hub P3 starts only after cleanup P1.T2 lands;
whichever lands second takes the next protocol version.

### P6: smoke

One smoke run at the end: `ofa task start` in a sandboxed Herdr
(`just test-live <herdr>`), spawn of a stub agent kind, report, wake. Then
`just format`, `just ci`, `just lint-linux`, `just lint-windows`, Android
gates, and the final advisor review.

Decision (user, 2026-12-22): the phone may confirm cancelling a task
(`POST /api/tasks/{id}/cancel` calls `tasks::cancel`: ends the open subtree,
stops its running agents, keeps worktrees). Recorded as an AGENTS.md exception.

Decision (user, 2026-12-22): the phone may approve a task waiting for approval
(beyond depth, kind or running limits; the total limit still holds). Recorded
as an AGENTS.md exception.
