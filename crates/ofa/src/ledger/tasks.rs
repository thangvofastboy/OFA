//! `tasks` and `task_limits`: the agent dispatch hub's task trees. A root
//! task is a supervisor agent; its children are the sub-agents it spawns.
//! Each root carries the limits the user confirmed when starting it, and a
//! child's limit check and insert run in one `BEGIN IMMEDIATE` transaction,
//! so two connections can never both take the last slot.
//!
//! Every state change is a compare-and-set on the states it expects, and a
//! terminal state is never rewritten: whoever wins a change is the one that
//! acts on it.
//!
//! A queued child starts only through [`Store::promote_queued`], which
//! checks its parent, its `after` task, the running limit and its tree's
//! pause in the same transaction: a child whose `after` task is done still
//! waits for a free running slot. `transition` refuses to start a queued
//! task.
mod approve;
mod controls;
mod place;
mod profiles;
mod report;
mod watch;

#[cfg(test)]
pub(crate) use profiles::MAX_PROFILES;
pub(crate) use profiles::ProfileChange;
pub(crate) use report::Closed;

use controls::{paused, retried};
use place::{insert, place, running};
use profiles::{check_profile, check_profiles, names_json};

use super::{Result, Store};
use crate::{company::Effort, teleport::AgentKind};
use chrono::{DateTime, Duration, Utc};
use rusqlite::{Connection, OptionalExtension, Params, Row, TransactionBehavior, params};

/// The most bytes of a task's prompt, title or report.
pub(crate) const MAX_TEXT_BYTES: usize = 16 * 1024;
/// The most bytes of a name: kind, model, role, effort, branch, host,
/// Herdr session, workspace, pane or agent name.
pub(crate) const MAX_NAME_BYTES: usize = 512;
/// The most bytes of a path: the repository or the worktree.
pub(crate) const MAX_PATH_BYTES: usize = 4096;
/// The most tasks one root holds, itself included, whatever its limits say,
/// so requests waiting for approval cannot pile up without end.
pub(crate) const MAX_TASKS_PER_ROOT: usize = 256;
/// Finished roots older than this are pruned with their children.
const KEEP_DAYS: i64 = 90;
/// The most roots one new root prunes.
pub(crate) const PRUNE_BATCH: usize = 16;
/// The terminal states as SQL, matching [`TaskState::is_terminal`].
pub(crate) const TERMINAL_SQL: &str =
    "'done', 'failed', 'finished_unreported', 'cancelled', 'denied'";

/// Why a task operation was refused.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("Task {after} is an ancestor of the new task, so it cannot report before it starts")]
    AfterIsAncestor { after: i64 },
    #[error("Task {after} is not in root task {root}")]
    AfterOutsideRoot { after: i64, root: i64 },
    #[error(
        "Task {after} waits on task {ancestor}, an ancestor of the new task, so it cannot report \
         before it starts"
    )]
    AfterWaitsOnAncestor { after: i64, ancestor: i64 },
    #[error("Task {id} was already re-run as task {by}")]
    AlreadyRetried { id: i64, by: i64 },
    #[error("Not a claude-swap profile name: {name:?}")]
    BadProfile { name: String },
    #[error("No task {id}")]
    NotFound { id: i64 },
    #[error("Task {id} is {state} and cannot start sub-tasks")]
    ParentNotActive { id: i64, state: TaskState },
    #[error("A task's {column} is {size} bytes; at most {limit} are kept")]
    TextTooLarge {
        column: &'static str,
        size: usize,
        limit: usize,
    },
    #[error("A tree allows {count} Claude profiles; at most {limit} are kept")]
    TooManyProfiles { count: usize, limit: usize },
    #[error("Root task {root} already holds {limit} tasks")]
    TooManyTasks { root: i64, limit: usize },
    // keep-sorted end
}

/// A closed set of names stored in one column: the enum, its `ALL` slice,
/// its stored name, and parsing that name back at the database boundary.
macro_rules! stored {
    ($(#[$meta:meta])* $name:ident in $column:literal {
        $($(#[$variant_meta:meta])* $variant:ident = $text:literal,)+
    }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$variant_meta])* $variant,)+
        }

        impl $name {
            pub(crate) const ALL: &'static [Self] = &[$(Self::$variant,)+];

            /// The stored name, a storage contract.
            pub(crate) fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }
        }

        impl std::str::FromStr for $name {
            type Err = super::Error;

            fn from_str(stored: &str) -> Result<Self> {
                Self::ALL
                    .iter()
                    .copied()
                    .find(|value| value.as_str() == stored)
                    .ok_or_else(|| unknown($column, stored))
            }
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(
                &self,
                serializer: S,
            ) -> std::result::Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }
    };
}

stored! {
    /// Where a task stands.
    TaskState in "state" {
        /// Waiting for its `after` task to report.
        Queued = "queued",
        /// Over a limit; only the user moves it on.
        AwaitingApproval = "awaiting_approval",
        /// Its agent is being launched; it holds a running slot.
        Starting = "starting",
        Running = "running",
        Done = "done",
        Failed = "failed",
        /// Its agent stopped without reporting.
        FinishedUnreported = "finished_unreported",
        Cancelled = "cancelled",
        Denied = "denied",
    }
}

stored! {
    /// Why a task waits for approval, was cancelled when requested, or was
    /// ended by the watcher.
    Reason in "reason" {
        DependencyFailed = "dependency_failed",
        KindNotAllowed = "kind_not_allowed",
        /// Its launch never produced a live agent.
        LaunchLost = "launch_lost",
        MaxDepth = "max_depth",
        MaxRunning = "max_running",
        MaxTotal = "max_total",
        /// Its parent ended while it was open.
        ParentEnded = "parent_ended",
        /// Its tree is paused; it starts once the tree is resumed.
        Paused = "paused",
        /// It asked for a Claude profile outside its tree's allowed list.
        ProfileNotAllowed = "profile_not_allowed",
    }
}

stored! {
    /// How a task's agent said its work went.
    ReportStatus in "report_status" {
        Done = "done",
        Failed = "failed",
    }
}

impl TaskState {
    /// Never left once reached.
    pub(crate) fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Done | Self::Failed | Self::FinishedUnreported | Self::Cancelled | Self::Denied
        )
    }

    /// Holds a running slot, and may spawn children.
    fn is_active(self) -> bool {
        matches!(self, Self::Starting | Self::Running)
    }
}

impl ReportStatus {
    fn state(self) -> TaskState {
        match self {
            Self::Done => TaskState::Done,
            Self::Failed => TaskState::Failed,
        }
    }
}

/// A root's limits, as the user confirmed them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Limits {
    pub(crate) max_running: u32,
    pub(crate) max_total: u32,
    pub(crate) max_depth: u32,
    /// Agent kinds that start without approval; empty allows none.
    pub(crate) allowed_kinds: Vec<String>,
    /// Claude profiles sub-agents may use without approval; empty allows
    /// any enabled one, the inverse of `allowed_kinds`.
    pub(crate) allowed_profiles: Vec<String>,
    /// In millionths of a US dollar, as the ledger counts cost. Only spend
    /// the ledger can measure counts against it.
    pub(crate) budget_micro_usd: Option<i64>,
}

/// A task on its way into the ledger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewTask {
    pub(crate) repo: String,
    pub(crate) title: String,
    pub(crate) prompt: String,
    pub(crate) role: Option<String>,
    pub(crate) kind: String,
    pub(crate) model: Option<String>,
    pub(crate) effort: Option<String>,
    /// The claude-swap profile it asks for; `None` is picked for it.
    pub(crate) profile: Option<String>,
    /// The task this one re-runs.
    pub(crate) retry_of: Option<i64>,
}

/// Where a task's agent was launched, as a run's `HerdrSession` records it.
/// `None` keeps what was recorded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Launch {
    /// An SSH destination; `None` is this machine.
    pub(crate) host: Option<String>,
    /// The Herdr `--session` name, as `orchestrator::place` gives it: on
    /// this machine `None` is the default session; an SSH host always names
    /// one, `"default"` for the default session.
    pub(crate) session: Option<String>,
    pub(crate) workspace: Option<String>,
    pub(crate) pane: Option<String>,
    /// Herdr's terminal id of the pane's terminal when the agent started:
    /// a pane id can be reused, a terminal id is not.
    pub(crate) terminal: Option<String>,
    pub(crate) agent_name: Option<String>,
    pub(crate) worktree: Option<String>,
    pub(crate) branch: Option<String>,
    /// The commit the worktree's branch started from.
    pub(crate) base: Option<String>,
    /// The claude-swap profile the agent runs under.
    pub(crate) profile: Option<String>,
}

/// What a state change does to a task's reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReasonChange {
    Keep,
    #[cfg_attr(not(test), expect(dead_code, reason = "the task commands use it"))]
    Clear,
    Set(Reason),
}

/// A task as the ledger keeps it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Task {
    pub(crate) id: i64,
    pub(crate) root_id: i64,
    pub(crate) parent_id: Option<i64>,
    pub(crate) repo: String,
    pub(crate) title: String,
    pub(crate) prompt: String,
    pub(crate) role: Option<String>,
    pub(crate) kind: String,
    pub(crate) model: Option<String>,
    pub(crate) effort: Option<String>,
    /// The claude-swap profile it asked for; `None` is picked for it.
    pub(crate) profile: Option<String>,
    /// The claude-swap profile its agent runs under; `None` for none.
    pub(crate) launch_profile: Option<String>,
    pub(crate) state: TaskState,
    pub(crate) after_id: Option<i64>,
    /// The task this one re-runs.
    pub(crate) retry_of: Option<i64>,
    pub(crate) host: Option<String>,
    pub(crate) session: Option<String>,
    pub(crate) workspace: Option<String>,
    pub(crate) pane: Option<String>,
    /// The pane's terminal id when its agent started; `None` when not
    /// recorded.
    pub(crate) terminal: Option<String>,
    pub(crate) agent_name: Option<String>,
    pub(crate) worktree: Option<String>,
    pub(crate) branch: Option<String>,
    /// The commit its worktree's branch started from; `None` for a task
    /// launched before it was recorded.
    pub(crate) base: Option<String>,
    /// Untrusted text from another agent.
    pub(crate) report: Option<String>,
    pub(crate) report_status: Option<ReportStatus>,
    pub(crate) reason: Option<Reason>,
    pub(crate) notice_delivered: bool,
    pub(crate) depth: u32,
    pub(crate) created_at: DateTime<Utc>,
    /// When it first entered `Starting` or `Running`.
    pub(crate) started_at: Option<DateTime<Utc>>,
    pub(crate) updated_at: DateTime<Utc>,
}

impl Task {
    /// Its agent kind, parsed once at the boundary.
    pub(crate) fn agent_kind(&self) -> Result<AgentKind> {
        AgentKind::parse(&self.kind).ok_or_else(|| unknown("kind", &self.kind))
    }

    /// Its effort, parsed once at the boundary; `None` leaves the default.
    pub(crate) fn effort_level(&self) -> Result<Option<Effort>> {
        self.effort
            .as_deref()
            .map(|effort| Effort::parse(effort).ok_or_else(|| unknown("effort", effort)))
            .transpose()
    }
}

/// Where a requested child landed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    pub(crate) id: i64,
    /// `Starting` within the limits, `Queued` behind its `after` task or
    /// in a paused tree, `AwaitingApproval` over a limit, or `Cancelled`
    /// after a failed one.
    pub(crate) state: TaskState,
    pub(crate) reason: Option<Reason>,
}

const COLUMNS: &str = "id, root_id, parent_id, repo, title, prompt, role, kind, model, effort, \
     state, after_id, host, session, workspace, pane, terminal, agent_name, worktree, branch, report, \
     report_status, reason, notice_delivered, depth, created_at, started_at, updated_at, retry_of, \
     base, profile, launch_profile";

impl Store {
    /// Records a new root task, `Starting`, with its limits and the slug of
    /// the company it was authorized under, and prunes a bounded batch of
    /// finished roots past retention in the same transaction. Returns its id.
    pub(crate) fn insert_root(
        &mut self,
        task: &NewTask,
        limits: &Limits,
        company: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<i64> {
        check_new(task)?;
        bounded_names([("company", company)])?;
        let kinds = names_json("allowed_kinds", &limits.allowed_kinds)?;
        let profiles = check_profiles(&limits.allowed_profiles)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        prune(&transaction, now)?;
        let id = insert(
            &transaction,
            task,
            None,
            0,
            None,
            TaskState::Starting,
            None,
            now,
        )?;
        transaction.execute(
            "INSERT INTO task_limits (root_id, max_running, max_total, max_depth, \
             allowed_kinds, budget_micro_usd, company, allowed_profiles) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                id,
                limits.max_running,
                limits.max_total,
                limits.max_depth,
                kinds,
                limits.budget_micro_usd,
                company,
                profiles
            ],
        )?;
        transaction.commit()?;
        Ok(id)
    }

    /// Records a child of `parent`, after `after` when given, and decides
    /// where it lands against its root's limits in the same transaction.
    /// `after` must be in the same root, and neither it nor any task it
    /// waits on (through `after`, transitively) may be `parent` or its
    /// ancestor: that task could never report before the child starts.
    ///
    /// A re-run (`retry_of` set) is refused when its task already has one
    /// that was not denied, checked in the same transaction so two taps
    /// cannot both insert.
    ///
    /// A queued child skips the running check; [`Self::promote_queued`]
    /// makes it when the child starts.
    pub(crate) fn insert_child(
        &mut self,
        parent: i64,
        task: &NewTask,
        after: Option<i64>,
        now: DateTime<Utc>,
    ) -> Result<Placed> {
        check_new(task)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let parent_task = read_one(&transaction, parent)?.ok_or(Error::NotFound { id: parent })?;
        if !parent_task.state.is_active() {
            return Err(Error::ParentNotActive {
                id: parent,
                state: parent_task.state,
            }
            .into());
        }
        if let Some(id) = task.retry_of
            && let Some(by) = retried(&transaction, id)?
        {
            return Err(Error::AlreadyRetried { id, by }.into());
        }
        let root = parent_task.root_id;
        let limits = read_limits(&transaction, root)?.ok_or(Error::NotFound { id: root })?;
        let held: i64 = transaction.query_row(
            "SELECT COUNT(*) FROM tasks WHERE root_id = ?1",
            params![root],
            |row| row.get(0),
        )?;
        if held >= MAX_TASKS_PER_ROOT as i64 {
            return Err(Error::TooManyTasks {
                root,
                limit: MAX_TASKS_PER_ROOT,
            }
            .into());
        }
        let dependency = match after {
            None => None,
            Some(after) => {
                let dependency = read_one(&transaction, after)?
                    .filter(|task| task.root_id == root)
                    .ok_or(Error::AfterOutsideRoot { after, root })?;
                match ancestor_on_chain(&transaction, after, parent)? {
                    None => {}
                    Some(found) if found == after => {
                        return Err(Error::AfterIsAncestor { after }.into());
                    }
                    Some(ancestor) => {
                        return Err(Error::AfterWaitsOnAncestor { after, ancestor }.into());
                    }
                }
                Some(dependency.state)
            }
        };
        let depth = parent_task.depth + 1;
        let (state, reason) = place(
            &transaction,
            root,
            depth,
            &limits,
            &task.kind,
            task.profile.as_deref(),
            dependency,
        )?;
        let id = insert(
            &transaction,
            task,
            Some((root, parent)),
            depth,
            after,
            state,
            reason,
            now,
        )?;
        if state.is_terminal() {
            // The caller learns it from the answer; no notice is owed.
            transaction.execute(
                "UPDATE tasks SET notice_delivered = 1 WHERE id = ?1",
                params![id],
            )?;
        }
        transaction.commit()?;
        Ok(Placed { id, state, reason })
    }

    /// Moves task `id` from any of `from` to `to`, changing its reason as
    /// `reason` says. False when it was in none of `from`; terminal states
    /// in `from` are ignored, so only one writer ever wins a change and a
    /// terminal task stays as it is.
    pub(crate) fn transition(
        &mut self,
        id: i64,
        from: &[TaskState],
        to: TaskState,
        reason: ReasonChange,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let Some(from) = open_states(from, to) else {
            return Ok(false);
        };
        let (keep, value) = match reason {
            ReasonChange::Keep => (true, None),
            ReasonChange::Clear => (false, None),
            ReasonChange::Set(reason) => (false, Some(reason.as_str())),
        };
        let at = now.timestamp_millis();
        let changed = self.connection.execute(
            &format!(
                "UPDATE tasks SET state = ?2, reason = CASE WHEN ?3 THEN reason ELSE ?4 END, \
                 started_at = COALESCE(started_at, ?5), updated_at = ?6 \
                 WHERE id = ?1 AND state IN ({from})"
            ),
            params![
                id,
                to.as_str(),
                keep,
                value,
                to.is_active().then_some(at),
                at
            ],
        )?;
        Ok(changed > 0)
    }

    /// Starts queued task `id` when its parent is active, its `after` task
    /// (if any) is done, its tree is not paused and its root has a free
    /// running slot, checking and moving it in one transaction so two
    /// writers never both take the last slot. False otherwise; it then
    /// stays queued. A done dependency does not lift `max_running`. Starting
    /// clears a `paused` reason.
    pub(crate) fn promote_queued(&mut self, id: i64, now: DateTime<Utc>) -> Result<bool> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let Some(task) = read_one(&transaction, id)? else {
            return Ok(false);
        };
        if task.state != TaskState::Queued {
            return Ok(false);
        }
        if let Some(parent) = task.parent_id
            && !read_one(&transaction, parent)?.is_some_and(|parent| parent.state.is_active())
        {
            return Ok(false);
        }
        if let Some(after) = task.after_id
            && !read_one(&transaction, after)?.is_some_and(|after| after.state == TaskState::Done)
        {
            return Ok(false);
        }
        let root = task.root_id;
        let limits = read_limits(&transaction, root)?.ok_or(Error::NotFound { id: root })?;
        if paused(&transaction, root)? {
            return Ok(false);
        }
        if running(&transaction, root)? >= i64::from(limits.max_running) {
            return Ok(false);
        }
        let at = now.timestamp_millis();
        transaction.execute(
            "UPDATE tasks SET state = ?2, started_at = COALESCE(started_at, ?3), updated_at = ?3, \
             reason = CASE WHEN reason = ?4 THEN NULL ELSE reason END \
             WHERE id = ?1",
            params![
                id,
                TaskState::Starting.as_str(),
                at,
                Reason::Paused.as_str()
            ],
        )?;
        transaction.commit()?;
        Ok(true)
    }

    /// Records where task `id`'s agent was launched. False when there is no
    /// such task or it is terminal: a finished task's pane may be reused.
    pub(crate) fn set_launch(
        &mut self,
        id: i64,
        launch: &Launch,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        check_launch(launch)?;
        let changed = self.connection.execute(
            &format!(
                "UPDATE tasks SET host = COALESCE(?2, host), session = COALESCE(?3, session), \
                 workspace = COALESCE(?4, workspace), pane = COALESCE(?5, pane), \
                 agent_name = COALESCE(?6, agent_name), worktree = COALESCE(?7, worktree), \
                 branch = COALESCE(?8, branch), terminal = COALESCE(?10, terminal), \
                 base = COALESCE(?11, base), launch_profile = COALESCE(?12, launch_profile), \
                 updated_at = ?9 \
                 WHERE id = ?1 AND state NOT IN ({TERMINAL_SQL})"
            ),
            params![
                id,
                launch.host,
                launch.session,
                launch.workspace,
                launch.pane,
                launch.agent_name,
                launch.worktree,
                launch.branch,
                now.timestamp_millis(),
                launch.terminal,
                launch.base,
                launch.profile,
            ],
        )?;
        Ok(changed > 0)
    }

    /// Marks the notice of terminal task `id` delivered. False when it was
    /// already, or the task is not terminal, so a notice goes out once.
    pub(crate) fn mark_notice_delivered(&mut self, id: i64) -> Result<bool> {
        let changed = self.connection.execute(
            &format!(
                "UPDATE tasks SET notice_delivered = 1 \
                 WHERE id = ?1 AND notice_delivered = 0 AND state IN ({TERMINAL_SQL})"
            ),
            params![id],
        )?;
        Ok(changed > 0)
    }

    pub(crate) fn task(&self, id: i64) -> Result<Option<Task>> {
        read_one(&self.connection, id)
    }

    /// Root `root` and every task under it, oldest first.
    pub(crate) fn tasks_of_root(&self, root: i64) -> Result<Vec<Task>> {
        tree(&self.connection, root)
    }

    /// The newest roots first, at most `limit` (and never more than
    /// [`MAX_TASKS_PER_ROOT`]).
    pub(crate) fn roots(&self, limit: usize) -> Result<Vec<Task>> {
        select(
            &self.connection,
            "parent_id IS NULL ORDER BY id DESC LIMIT ?1",
            params![limit.min(MAX_TASKS_PER_ROOT) as i64],
        )
    }

    /// `parent`'s children, oldest first.
    pub(crate) fn children(&self, parent: i64) -> Result<Vec<Task>> {
        select(
            &self.connection,
            "parent_id = ?1 ORDER BY id LIMIT ?2",
            params![parent, MAX_TASKS_PER_ROOT as i64],
        )
    }

    /// `parent`'s terminal children whose notice is not delivered yet.
    pub(crate) fn undelivered(&self, parent: i64) -> Result<Vec<Task>> {
        select(
            &self.connection,
            &format!(
                "parent_id = ?1 AND notice_delivered = 0 AND state IN ({TERMINAL_SQL}) \
                 ORDER BY id LIMIT ?2"
            ),
            params![parent, MAX_TASKS_PER_ROOT as i64],
        )
    }

    /// The newest task still open in `pane` of Herdr `session` on `host`,
    /// recorded as [`Launch`] says: `None` is this machine, whose default
    /// session is `None`; an SSH host's default session is `"default"`. Pane ids recur, so finished tasks never
    /// match.
    pub(crate) fn task_by_pane(
        &self,
        host: Option<&str>,
        session: Option<&str>,
        pane: &str,
    ) -> Result<Option<Task>> {
        Ok(select(
            &self.connection,
            &format!(
                "pane = ?1 AND host IS ?2 AND session IS ?3 AND state NOT IN ({TERMINAL_SQL}) \
                 ORDER BY id DESC LIMIT 1"
            ),
            params![pane, host, session],
        )?
        .pop())
    }

    /// Root `root`'s limits.
    pub(crate) fn limits(&self, root: i64) -> Result<Option<Limits>> {
        read_limits(&self.connection, root)
    }

    /// The slug of the company root `root` was authorized under; `None`
    /// for none, or no such root.
    pub(crate) fn company(&self, root: i64) -> Result<Option<String>> {
        Ok(self
            .connection
            .query_row(
                "SELECT company FROM task_limits WHERE root_id = ?1",
                params![root],
                |row| row.get(0),
            )
            .optional()?
            .flatten())
    }
}

fn unknown(column: &'static str, value: &str) -> super::Error {
    super::Error::Unknown {
        column,
        value: value.to_owned(),
    }
}

/// `states` as an SQL list of their stored names. The names are fixed
/// literals, never input, so formatting them into SQL is safe.
fn sql_list(states: impl IntoIterator<Item = TaskState>) -> String {
    states
        .into_iter()
        .map(|state| format!("'{}'", state.as_str()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The states of `from` a change to `to` may leave, as an SQL list; `None`
/// when there are none. Terminal states are never left, and a queued task
/// starts only through [`Store::promote_queued`], which checks for a slot.
fn open_states(from: &[TaskState], to: TaskState) -> Option<String> {
    let open = from.iter().copied().filter(|state| {
        !state.is_terminal() && *state != to && !(*state == TaskState::Queued && to.is_active())
    });
    let list = sql_list(open);
    (!list.is_empty()).then_some(list)
}

fn bounded(column: &'static str, text: &str, limit: usize) -> Result<()> {
    if text.len() > limit {
        return Err(Error::TextTooLarge {
            column,
            size: text.len(),
            limit,
        }
        .into());
    }
    Ok(())
}

fn bounded_names<'a>(
    names: impl IntoIterator<Item = (&'static str, Option<&'a str>)>,
) -> Result<()> {
    names.into_iter().try_for_each(|(column, name)| {
        name.map_or(Ok(()), |name| bounded(column, name, MAX_NAME_BYTES))
    })
}

fn check_new(task: &NewTask) -> Result<()> {
    bounded("title", &task.title, MAX_TEXT_BYTES)?;
    bounded("prompt", &task.prompt, MAX_TEXT_BYTES)?;
    bounded("repo", &task.repo, MAX_PATH_BYTES)?;
    bounded_names([
        ("kind", Some(task.kind.as_str())),
        ("role", task.role.as_deref()),
        ("model", task.model.as_deref()),
        ("effort", task.effort.as_deref()),
    ])?;
    task.profile.as_deref().map_or(Ok(()), check_profile)
}

fn check_launch(launch: &Launch) -> Result<()> {
    if let Some(worktree) = &launch.worktree {
        bounded("worktree", worktree, MAX_PATH_BYTES)?;
    }
    bounded_names([
        ("host", launch.host.as_deref()),
        ("session", launch.session.as_deref()),
        ("workspace", launch.workspace.as_deref()),
        ("pane", launch.pane.as_deref()),
        ("terminal", launch.terminal.as_deref()),
        ("agent_name", launch.agent_name.as_deref()),
        ("branch", launch.branch.as_deref()),
        ("base", launch.base.as_deref()),
    ])?;
    launch.profile.as_deref().map_or(Ok(()), check_profile)
}

/// The task on `after`'s chain (`after`, the task it waits on, and so on)
/// that is `task` or one of its ancestors, preferring `after` itself; such
/// a task cannot report before a new child of `task` starts. `UNION` and
/// the `LIMIT`s end both walks even when a corrupt row makes a cycle.
fn ancestor_on_chain(connection: &Connection, after: i64, task: i64) -> Result<Option<i64>> {
    Ok(connection
        .query_row(
            "WITH RECURSIVE up(id) AS (SELECT ?2 UNION \
             SELECT tasks.parent_id FROM tasks JOIN up ON tasks.id = up.id \
             WHERE tasks.parent_id IS NOT NULL LIMIT ?3), \
             chain(id) AS (SELECT ?1 UNION \
             SELECT tasks.after_id FROM tasks JOIN chain ON tasks.id = chain.id \
             WHERE tasks.after_id IS NOT NULL LIMIT ?3) \
             SELECT id FROM chain WHERE id IN (SELECT id FROM up) \
             ORDER BY id = ?1 DESC LIMIT 1",
            params![after, task, MAX_TASKS_PER_ROOT as i64],
            |row| row.get(0),
        )
        .optional()?)
}

/// Deletes up to [`PRUNE_BATCH`] roots whose whole tree finished before
/// the retention horizon, oldest first, with their tasks and limits. A
/// finished root with a task still open or recently changed is kept.
fn prune(connection: &Connection, now: DateTime<Utc>) -> Result<()> {
    let horizon = (now - Duration::days(KEEP_DAYS)).timestamp_millis();
    let roots: Vec<i64> = {
        let mut statement = connection.prepare_cached(&format!(
            "SELECT id FROM tasks AS root WHERE parent_id IS NULL \
             AND NOT EXISTS (SELECT 1 FROM tasks AS member WHERE member.root_id = root.id \
             AND (member.state NOT IN ({TERMINAL_SQL}) OR member.updated_at >= ?1)) \
             ORDER BY id LIMIT ?2"
        ))?;
        let rows = statement.query_map(params![horizon, PRUNE_BATCH as i64], |row| row.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for root in roots {
        connection.execute("DELETE FROM tasks WHERE root_id = ?1", params![root])?;
        connection.execute("DELETE FROM task_limits WHERE root_id = ?1", params![root])?;
    }
    Ok(())
}

fn read_limits(connection: &Connection, root: i64) -> Result<Option<Limits>> {
    let row = connection
        .query_row(
            "SELECT max_running, max_total, max_depth, allowed_kinds, budget_micro_usd, \
             allowed_profiles FROM task_limits WHERE root_id = ?1",
            params![root],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get::<_, String>(3)?,
                    row.get(4)?,
                    row.get::<_, String>(5)?,
                ))
            },
        )
        .optional()?;
    let Some((max_running, max_total, max_depth, kinds, budget_micro_usd, profiles)) = row else {
        return Ok(None);
    };
    let names = |column: &'static str, text: &str| -> Result<Vec<String>> {
        serde_json::from_str(text).map_err(|source| super::Error::Json { column, source })
    };
    Ok(Some(Limits {
        max_running,
        max_total,
        max_depth,
        allowed_kinds: names("allowed_kinds", &kinds)?,
        allowed_profiles: names("allowed_profiles", &profiles)?,
        budget_micro_usd,
    }))
}

/// Root `root` and every task under it, oldest first.
fn tree(connection: &Connection, root: i64) -> Result<Vec<Task>> {
    select(
        connection,
        "root_id = ?1 ORDER BY id LIMIT ?2",
        params![root, MAX_TASKS_PER_ROOT as i64],
    )
}

fn read_one(connection: &Connection, id: i64) -> Result<Option<Task>> {
    Ok(select(connection, "id = ?1", params![id])?.pop())
}

/// The tasks `filter`, a fixed SQL condition, selects.
fn select(connection: &Connection, filter: &str, params: impl Params) -> Result<Vec<Task>> {
    let mut statement =
        connection.prepare_cached(&format!("SELECT {COLUMNS} FROM tasks WHERE {filter}"))?;
    let rows = statement.query_map(params, |row| Ok(task_from_row(row)))?;
    rows.map(|row| row?).collect()
}

fn task_from_row(row: &Row<'_>) -> Result<Task> {
    let at = |millis: i64| DateTime::from_timestamp_millis(millis).unwrap_or_default();
    Ok(Task {
        id: row.get("id")?,
        root_id: row.get("root_id")?,
        parent_id: row.get("parent_id")?,
        repo: row.get("repo")?,
        title: row.get("title")?,
        prompt: row.get("prompt")?,
        role: row.get("role")?,
        kind: row.get("kind")?,
        model: row.get("model")?,
        effort: row.get("effort")?,
        profile: row.get("profile")?,
        launch_profile: row.get("launch_profile")?,
        state: row.get::<_, String>("state")?.parse()?,
        after_id: row.get("after_id")?,
        retry_of: row.get("retry_of")?,
        host: row.get("host")?,
        session: row.get("session")?,
        workspace: row.get("workspace")?,
        pane: row.get("pane")?,
        terminal: row.get("terminal")?,
        agent_name: row.get("agent_name")?,
        worktree: row.get("worktree")?,
        branch: row.get("branch")?,
        base: row.get("base")?,
        report: row.get("report")?,
        report_status: parsed(row, "report_status")?,
        reason: parsed(row, "reason")?,
        notice_delivered: row.get("notice_delivered")?,
        depth: row.get("depth")?,
        created_at: at(row.get("created_at")?),
        started_at: row.get::<_, Option<i64>>("started_at")?.map(at),
        updated_at: at(row.get("updated_at")?),
    })
}

/// A nullable column holding one of a closed set of stored names.
fn parsed<T>(row: &Row<'_>, column: &str) -> Result<Option<T>>
where
    T: std::str::FromStr<Err = super::Error>,
{
    row.get::<_, Option<String>>(column)?
        .map(|stored| stored.parse())
        .transpose()
}
