//! The task watcher: one app-level worker moves task trees on from what the
//! windows' Herdr snapshots say about each task's agent. A sub-task whose
//! launch never produced a live agent fails; a task whose agent is up after
//! the starting grace runs; a running sub-task whose agent went idle, or
//! away, without reporting ends `finished_unreported`; a queued task starts
//! once its `after` task is done and a running slot is free, or is
//! cancelled when that task ended otherwise; a task whose parent ended is
//! cancelled. Then [`super::wake`] tells parents. A root is never ended
//! here, idle, gone or stuck starting: it may be waiting on the user, and
//! its notices stay owed and its children run on until the user decides.
//!
//! Each task it ends gets a `task_ended` timeline entry.
//!
//! The decisions ([`plan`]) are pure: open tasks, what the snapshots show
//! and an explicit `Instant` in, steps out. Grace timers live only in
//! memory, started when the watcher first sees an agent stop, so a watcher
//! started with the app rebuilds them from the ledger's open tasks with a
//! fresh grace period each. A grace runs only over sightings no further
//! apart than the bound the caller gives: a pass that comes late, after a
//! long pass, starts its timers again. `Instant` does not count a suspend on
//! every platform (Linux's monotonic clock stops while the machine sleeps),
//! so each pass also brings the wall clock: one that moved on more than the
//! `Instant` and the bound means the machine slept, and every timer starts
//! again. Passes held up past the bound every time never end a grace: a
//! known limit, as a stalled host bounds each call it makes. Each step is a
//! ledger compare-and-set, so a report racing the watcher wins or loses
//! whole.
//!
//! A pass only claims a queued task's start; its launch, which makes a
//! worktree and waits on Herdr's agent start, runs apart in [`launch`], one
//! at a time, so a pass never waits on it.
use super::{Env, Result, launch, recorded_session, report::stop, wake};
use crate::ledger::{Reason, ReasonChange, Store, Task, TaskState, TimelineKind, actor};
use crate::teleport::AgentKind;
use chrono::Utc;
use herdr_client::protocol::AgentStatus;
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant, SystemTime},
};

/// How long a running sub-task's agent may sit idle, or be gone, before the
/// task ends unreported.
pub(crate) const RUNNING_GRACE: Duration = Duration::from_secs(60);
/// How long a starting task may go without a live agent before its launch
/// counts as lost, or with one before it counts as running. Longer than a
/// launch takes: the worktree, then Herdr's 90 s agent start.
pub(crate) const STARTING_GRACE: Duration = Duration::from_secs(5 * 60);
/// How long a handed-off launch may run before the next pass cancels it, so
/// one whose `herdr` calls hang cannot hold back every later launch.
/// Shorter than [`STARTING_GRACE`] by more than a pass interval plus the
/// time a cancelled call takes to give up, so a hung launch is cancelled
/// and cleans up before a pass takes it for lost or adopts its agent.
pub(crate) const LAUNCH_DEADLINE: Duration = STARTING_GRACE.saturating_sub(Duration::from_secs(30));

/// An SSH destination (`None` for this machine) and Herdr session, as
/// tasks record them.
type Place = (Option<String>, Option<String>);

/// The agents of every Herdr session a window is connected to, by pane, as
/// their snapshots last showed them: the kind Herdr detected (`None` for
/// none, or one OFA does not know) and its status. A session that is not
/// here is unknown, not empty: nothing is decided about its tasks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Observed {
    sessions: HashMap<Place, HashMap<String, (Option<AgentKind>, AgentStatus)>>,
}

impl Observed {
    /// Records that the Herdr `session` on `host` is connected and runs
    /// `agents`, each by pane with its kind and status. Either spelling of a
    /// default session works.
    pub(crate) fn connected(
        &mut self,
        host: Option<&str>,
        session: Option<&str>,
        agents: impl IntoIterator<Item = (String, Option<AgentKind>, AgentStatus)>,
    ) {
        let place = (
            host.map(str::to_owned),
            recorded_session(host, session).map(str::to_owned),
        );
        self.sessions.entry(place).or_default().extend(
            agents
                .into_iter()
                .map(|(pane, kind, status)| (pane, (kind, status))),
        );
    }

    /// What is known of `task`'s agent.
    ///
    /// Herdr's snapshots list detected agents only: `herdr api snapshot`
    /// showed 7 agents for 11 panes, none with `agent: null`, and the panes
    /// without one only in `panes` with status `unknown`. That the binary
    /// client snapshot does the same is not proven, and OFA's own
    /// projections add no filter (`sidebar::agents::panel_agents` lists
    /// `snapshot.agents` as given and `agent_name` falls back when `agent`
    /// is `None`), so a pane listed with no agent, or another kind than the
    /// task's, reads like an unlisted one: the task's agent left. Another
    /// kind there also means the pane id was reused, so the pane is never
    /// treated as the task's. Its own kind is there whatever its status,
    /// one Herdr does not know included. The snapshot's agents carry no
    /// terminal id, so a pane reused
    /// by the same kind of agent cannot be told apart here; the stop keys
    /// check the terminal through `herdr agent get`.
    pub(super) fn seen(&self, task: &Task) -> Seen {
        // No pane yet: a launch still making its worktree, or one that died
        // before it recorded one. Of the tasks judged here only a starting
        // one lacks a pane, and its grace covers the worktree.
        let Some(pane) = &task.pane else {
            return Seen::Gone;
        };
        let place = (task.host.clone(), task.session.clone());
        let Some(agents) = self.sessions.get(&place) else {
            return Seen::Unknown;
        };
        let own = task.agent_kind().ok();
        match agents.get(pane) {
            Some((Some(kind), status)) if Some(*kind) == own => Seen::Live(*status),
            _ => Seen::Gone,
        }
    }
}

/// What the snapshots show of one task's agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Seen {
    /// Its session is not connected in any window.
    Unknown,
    /// Its session is connected and its pane shows no agent of its kind,
    /// or it has no pane recorded.
    Gone,
    /// Its pane shows its kind of agent, with this status.
    Live(AgentStatus),
}

/// One change the watcher makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Mark running a starting task whose agent is up after the starting
    /// grace: its launch ended without saying so, as when the app quit.
    Adopt(i64),
    /// Cancel a queued task whose `after` task ended other than done.
    DependencyFailed(i64),
    /// Fail a starting sub-task that never got a live agent, freeing its
    /// slot.
    LaunchLost(i64),
    /// Cancel an open task whose parent ended, with its open sub-tasks.
    Orphaned(i64),
    /// Start a queued task whose `after` task is done, if a slot is free.
    Promote(i64),
    /// End a running sub-task whose agent stopped without reporting.
    Unreported(i64),
}

/// The grace timers, by task.
pub(super) type Timers = HashMap<i64, Timer>;

/// In which phase, since when, and when last the watcher has seen a
/// running task's agent stopped, or a starting task's session at all. A
/// phase is the task's state and, while starting, whether its agent was
/// live, so a starting task is adopted or failed only after a whole grace
/// of one or the other, and a timer started while a task was starting never
/// counts towards its running grace.
#[derive(Clone, Copy, Debug)]
pub(super) struct Timer {
    last: Instant,
    phase: (TaskState, bool),
    since: Instant,
}

/// What to do about `open`, the open tasks oldest first, at `now`, when
/// sightings more than `max_gap` apart do not count as continuous.
/// `known` holds the state of every task an open one names as parent or
/// `after`; `waiting` tells whether a task has an open sub-task or a
/// sub-task's notice not yet delivered. Promotions come last, oldest first,
/// so slots the other steps free are theirs. An idle agent ends only a
/// sub-task with nothing to wait for: one waiting on its own sub-tasks, or
/// for their notices, is how a supervisor waits. A gone agent ends any
/// running sub-task, open sub-tasks and all. Roots are the user's to end.
pub(super) fn plan(
    open: &[Task],
    known: &HashMap<i64, TaskState>,
    waiting: impl Fn(i64) -> bool,
    observed: &Observed,
    now: Instant,
    max_gap: Duration,
    timers: &mut Timers,
) -> Vec<Step> {
    let ended = |id: i64| known.get(&id).is_none_or(|state| state.is_terminal());
    let mut steps = Vec::new();
    let mut promotions = Vec::new();
    for task in open {
        if task.parent_id.is_some_and(ended) {
            steps.push(Step::Orphaned(task.id));
            continue;
        }
        let seen = observed.seen(task);
        match task.state {
            TaskState::Queued => match task.after_id.map(|after| known.get(&after)) {
                Some(Some(TaskState::Done)) | None => promotions.push(Step::Promote(task.id)),
                Some(None) => steps.push(Step::DependencyFailed(task.id)),
                Some(Some(state)) if state.is_terminal() => {
                    steps.push(Step::DependencyFailed(task.id));
                }
                Some(Some(_)) => {}
            },
            TaskState::Starting => {
                // Judged only once a whole grace ran with its session shown
                // and its agent live, or not, throughout: a launch takes
                // less, so its own report of running would have come first.
                let live = matches!(seen, Seen::Live(_));
                let shown = seen != Seen::Unknown;
                if due(timers, task, live, shown, now, STARTING_GRACE, max_gap) {
                    match seen {
                        Seen::Live(_) => steps.push(Step::Adopt(task.id)),
                        _ if task.parent_id.is_none() => {}
                        _ => steps.push(Step::LaunchLost(task.id)),
                    }
                }
            }
            TaskState::Running => {
                let stopped = task.parent_id.is_some()
                    && match seen {
                        Seen::Gone => true,
                        Seen::Live(AgentStatus::Idle | AgentStatus::Done) => !waiting(task.id),
                        Seen::Live(_) | Seen::Unknown => false,
                    };
                if due(timers, task, false, stopped, now, RUNNING_GRACE, max_gap) {
                    steps.push(Step::Unreported(task.id));
                }
            }
            _ => {}
        }
    }
    timers.retain(|id, _| {
        open.iter().any(|task| {
            task.id == *id && matches!(task.state, TaskState::Starting | TaskState::Running)
        })
    });
    steps.extend(promotions);
    steps
}

/// Whether `task`'s timer ran out its `grace`: started at the first
/// sighting in its current phase (its state and whether `live`) that
/// `counts` (a running agent stopped, a starting task's session shown),
/// started again at one more than `max_gap` after the last, and cleared at
/// any that does not count.
fn due(
    timers: &mut Timers,
    task: &Task,
    live: bool,
    counts: bool,
    now: Instant,
    grace: Duration,
    max_gap: Duration,
) -> bool {
    if !counts {
        timers.remove(&task.id);
        return false;
    }
    let phase = (task.state, live);
    let fresh = Timer {
        last: now,
        phase,
        since: now,
    };
    let timer = timers.entry(task.id).or_insert(fresh);
    if timer.phase != phase || now.saturating_duration_since(timer.last) > max_gap {
        *timer = fresh;
    }
    timer.last = now;
    now.saturating_duration_since(timer.since) >= grace
}

/// The watcher's memory between passes: when the last pass ran, by
/// `Instant` and wall clock, its grace timers and the pace of notices to
/// each parent.
#[derive(Debug, Default)]
pub(crate) struct Watcher {
    last: Option<(Instant, SystemTime)>,
    pace: wake::Pace,
    timers: Timers,
}

/// Whether the machine slept between passes at `last` and `now`, each an
/// `Instant` and the wall clock: the wall clock moved on more than the
/// `Instant` did and `max_gap` besides. A clock set back is no sleep.
pub(super) fn slept(
    last: (Instant, SystemTime),
    now: (Instant, SystemTime),
    max_gap: Duration,
) -> bool {
    let wall = now.1.duration_since(last.1).unwrap_or_default();
    wall > now
        .0
        .saturating_duration_since(last.0)
        .saturating_add(max_gap)
}

impl Watcher {
    /// One pass at `now`, an `Instant` and the wall clock, over the ledger
    /// `store` with what `observed` shows; `max_gap` is the longest two
    /// passes may be apart and still count as watching throughout (see
    /// [`plan`] and [`slept`]). A step that fails is logged and the rest go
    /// on. Timers and pace of tasks no longer open are dropped as it goes.
    ///
    /// When `may_launch`, no launch being in flight, it moves the oldest
    /// queued task that may start to `starting` and returns its id: the
    /// caller hands it to [`launch`] apart from the pass. Otherwise queued
    /// tasks wait, so none sits `starting` without a launch on the way.
    /// Blocks: run it off the UI thread.
    pub(crate) fn tick(
        &mut self,
        env: &Env<'_>,
        store: &mut Store,
        observed: &Observed,
        now: (Instant, SystemTime),
        max_gap: Duration,
        may_launch: bool,
    ) -> Result<Option<i64>> {
        if self
            .last
            .replace(now)
            .is_some_and(|last| slept(last, now, max_gap))
        {
            self.timers.clear();
        }
        let (now, _) = now;
        let mut open = store.open_tasks()?;
        let mut known: HashMap<i64, TaskState> =
            open.iter().map(|task| (task.id, task.state)).collect();
        let named: HashSet<i64> = open
            .iter()
            .flat_map(|task| [task.parent_id, task.after_id])
            .flatten()
            .filter(|id| !known.contains_key(id))
            .collect();
        let mut unreadable = HashSet::new();
        for id in named {
            match store.task(id) {
                Ok(Some(task)) => {
                    known.insert(id, task.state);
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(%error, task = id, "The task watcher cannot read a task");
                    unreadable.insert(id);
                }
            }
        }
        // Read as gone, a row that could not be read would cancel the tasks
        // that name it: they wait for the next pass instead.
        open.retain(|task| {
            [task.parent_id, task.after_id]
                .into_iter()
                .flatten()
                .all(|id| !unreadable.contains(&id))
        });
        // A task whose agent is being switched to another profile has no
        // agent for a while; `known` keeps it open for its sub-tasks.
        open.retain(|task| !super::switch::Switching::active(env.ledger, task.id));
        let waiting = |id| {
            store.waiting_on_children(id).unwrap_or_else(|error| {
                tracing::warn!(%error, task = id, "The task watcher cannot read a task's sub-tasks");
                true
            })
        };
        let steps = plan(
            &open,
            &known,
            waiting,
            observed,
            now,
            max_gap,
            &mut self.timers,
        );
        let (promotions, quick): (Vec<Step>, Vec<Step>) = steps
            .into_iter()
            .partition(|step| matches!(step, Step::Promote(_)));
        for step in quick {
            run(env, store, &open, step);
        }
        wake::deliver(env, store, observed, now, &mut self.pace)?;
        if !may_launch {
            return Ok(None);
        }
        for step in promotions {
            let id = step_id(step);
            match store.promote_queued(id, Utc::now()) {
                Ok(true) => return Ok(Some(id)),
                Ok(false) => {}
                Err(error) => {
                    tracing::warn!(%error, task = id, "The task watcher could not start a task");
                }
            }
        }
        Ok(None)
    }
}

/// Launches task `id`, which a pass moved to `starting`; a task no longer
/// starting is left alone. A launch that fails marks the task failed and
/// removes the worktree it made; the failure is logged, and a
/// `task_ended` timeline entry is written only when this launch made the
/// task fail: one cancelled, failed or adopted by something else first
/// was noted by that. Blocks for the whole launch: never run it in a pass
/// or on the UI thread.
pub(crate) fn launch(env: &Env<'_>, store: &mut Store, id: i64) {
    settle(store, id, |store| launch::child(env, store, id));
}

/// Fails task `id`, which a pass moved to `starting`, whose launch could
/// not run at all because of `cause`, as [`launch`] fails one whose launch
/// failed.
pub(crate) fn not_launched(store: &mut Store, id: i64, cause: super::Error) {
    settle(store, id, |store| {
        launch::failing(store, id, |_| Err(cause))
    });
}

/// Runs `run`, a launch of task `id` through [`launch::failing`], when the
/// task is still starting, and notes the end of one it failed.
fn settle(store: &mut Store, id: i64, run: impl FnOnce(&mut Store) -> Result<launch::Launched>) {
    match store.task(id) {
        Ok(Some(task)) if task.state == TaskState::Starting => {}
        Ok(_) => return,
        Err(error) => {
            tracing::warn!(%error, task = id, "The task watcher cannot read a task to launch");
            return;
        }
    }
    let Err(error) = run(store) else {
        return;
    };
    tracing::warn!(%error, task = id, "A task the watcher started did not launch");
    if matches!(error, super::Error::LaunchFailed { marked: true, .. })
        && let Ok(Some(failed)) = store.task(id)
    {
        ended(store, &failed, failed.state, failed.reason, &[]);
    }
}

/// Makes `step` about one of `open`; a failure is logged.
fn run(env: &Env<'_>, store: &mut Store, open: &[Task], step: Step) {
    let Some(task) = open.iter().find(|task| step_id(step) == task.id) else {
        return;
    };
    if let Err(error) = apply(env, store, step, task) {
        tracing::warn!(%error, task = task.id, ?step, "A task watcher step failed");
    }
}

fn step_id(step: Step) -> i64 {
    match step {
        Step::Adopt(id)
        | Step::DependencyFailed(id)
        | Step::LaunchLost(id)
        | Step::Orphaned(id)
        | Step::Promote(id)
        | Step::Unreported(id) => id,
    }
}

/// Makes `step` about `task`, as it was when planned.
fn apply(env: &Env<'_>, store: &mut Store, step: Step, task: &Task) -> Result<()> {
    let now = Utc::now();
    let open = [
        TaskState::Queued,
        TaskState::AwaitingApproval,
        TaskState::Starting,
        TaskState::Running,
    ];
    let (from, to, reason): (&[TaskState], TaskState, Option<Reason>) = match step {
        Step::Adopt(id) => {
            store.transition(
                id,
                &[TaskState::Starting],
                TaskState::Running,
                ReasonChange::Keep,
                now,
            )?;
            return Ok(());
        }
        Step::DependencyFailed(id) => {
            let reason = Reason::DependencyFailed;
            let cancelled = TaskState::Cancelled;
            let changed = store.transition(
                id,
                &[TaskState::Queued],
                cancelled,
                ReasonChange::Set(reason),
                now,
            )?;
            if changed {
                ended(store, task, cancelled, Some(reason), &[]);
            }
            return Ok(());
        }
        // A pass promotes on its own, see `Watcher::tick`.
        Step::Promote(_) => return Ok(()),
        Step::LaunchLost(_) => (
            &[TaskState::Starting],
            TaskState::Failed,
            Some(Reason::LaunchLost),
        ),
        Step::Orphaned(_) => (&open, TaskState::Cancelled, Some(Reason::ParentEnded)),
        Step::Unreported(_) => (&[TaskState::Running], TaskState::FinishedUnreported, None),
    };
    let Some(cancelled) = store.end_with_subtree(task.id, from, to, reason, now)? else {
        return Ok(());
    };
    ended(store, task, to, reason, &cancelled);
    // An orphan's own agent is stopped too; a task that stopped reporting
    // keeps its idle agent for the user to look at.
    let own = (to == TaskState::Cancelled
        && matches!(task.state, TaskState::Starting | TaskState::Running))
    .then_some(task);
    for stopped in own.into_iter().chain(&cancelled) {
        if let Some(pane) = &stopped.pane {
            stop(env, stopped, pane);
        }
    }
    Ok(())
}

/// Records in `task`'s timeline that the watcher ended it in `state`, with
/// the sub-tasks it `cancelled` along. A task that never launched has no
/// host recorded yet: its parent's is where it would have run.
fn ended(
    store: &mut Store,
    task: &Task,
    state: TaskState,
    reason: Option<Reason>,
    cancelled: &[Task],
) {
    let host = task.host.clone().or_else(|| {
        let parent = task.parent_id?;
        store.task(parent).ok().flatten()?.host
    });
    let cancelled: Vec<i64> = cancelled.iter().map(|child| child.id).collect();
    super::note(
        store,
        task,
        host.as_deref(),
        TimelineKind::TaskEnded,
        actor::APP,
        serde_json::json!({
            "cancelled": cancelled,
            "reason": reason,
            "state": state,
        }),
    );
}
