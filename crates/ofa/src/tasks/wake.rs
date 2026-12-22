//! Telling a parent its sub-tasks ended: one fixed line typed into the
//! parent's pane through `herdr agent prompt`, naming each child's id, role
//! and state and how to read its report. The report itself is untrusted
//! text from another agent and is never typed.
//!
//! Exactly once: a child's notice is marked delivered (a ledger
//! compare-and-set) only after its line was typed, and one process-wide
//! lock is held from re-reading what is owed to marking it, so two passes
//! never type the same notice. A send that fails leaves it owed for the
//! next pass. A crash between typing and marking can type it again later;
//! nothing can make a pane and the ledger change together.
//!
//! A line waits until the parent's agent is idle, so it never lands
//! mid-turn, and keeps the pace messages between agents keep. It goes only
//! to a pane that shows the parent's own kind of agent: a pane id is reused
//! once its agent is gone. The snapshot's agents carry no terminal id, so,
//! unlike the stop keys, this cannot tell the parent's agent from a later
//! one of the same kind in its pane. A parent that is gone keeps its
//! notices owed. A parent that ended owes nobody a line: its children's
//! notices are marked delivered without one. A root's own end is the
//! user's to see.
use super::{Env, Error, Result, watch::Observed, watch::Seen};
use crate::agent_message::allow::Burst;
use crate::config::Tasks;
use crate::ledger::{Store, Task, TaskState};
use crate::orchestrator::target_at;
use crate::teleport::Host;
use herdr_client::protocol::AgentStatus;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// The most children one line names; the rest wait for the next pass.
pub(super) const MAX_PER_LINE: usize = 4;
/// How long after a line the parent gets no other, so the agent has turned
/// busy before its status is trusted to be idle again.
pub(super) const SETTLE: Duration = Duration::from_secs(10);
/// How long a parent's pace is kept after its last line: the burst window.
const FORGET: Duration = Duration::from_secs(60);

/// Held from reading what is owed until it is marked delivered. Anything
/// else that marks notices delivered, such as `ofa task wait`, takes it too.
static DELIVERING: Mutex<()> = Mutex::new(());

/// Lines typed lately, by parent task.
#[derive(Debug, Default)]
pub(super) struct Pace {
    parents: HashMap<i64, Sent>,
}

#[derive(Debug, Default)]
struct Sent {
    burst: Burst,
    last: Option<Instant>,
}

impl Pace {
    /// Whether a line may go to `parent` at `now`; counts it when it may.
    fn take(&mut self, parent: i64, now: Instant) -> bool {
        let sent = self.parents.entry(parent).or_default();
        if sent
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < SETTLE)
        {
            return false;
        }
        if !sent.burst.take(now) {
            return false;
        }
        sent.last = Some(now);
        true
    }
}

/// What becomes of the notices owed to one parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Delivery {
    /// The parent ended or is gone from the ledger: mark them, type nothing.
    Discard,
    /// Not now: the parent's agent is busy, unknown, or not started.
    Hold,
    /// Type them into the parent's pane now.
    Send,
}

/// What to do with notices owed to `parent` given what `observed` shows.
pub(super) fn delivery(parent: Option<&Task>, observed: &Observed) -> Delivery {
    let Some(parent) = parent.filter(|parent| !parent.state.is_terminal()) else {
        return Delivery::Discard;
    };
    if parent.state != TaskState::Running {
        return Delivery::Hold;
    }
    match observed.seen(parent) {
        Seen::Live(AgentStatus::Idle | AgentStatus::Done) => Delivery::Send,
        _ => Delivery::Hold,
    }
}

/// The line telling a parent `children` ended: only ids (a re-run's
/// original from the ledger too), states and roles the config accepts,
/// never report text.
pub(super) fn line(children: &[Task]) -> String {
    let mut line = String::new();
    for child in children {
        line.push_str(&format!("[ofa task {}", child.id));
        if let Some(role) = child.role.as_deref().filter(|role| Tasks::valid_role(role)) {
            line.push(' ');
            line.push_str(role);
        }
        line.push_str(&format!(" {}", child.state));
        if let Some(original) = child.retry_of {
            line.push_str(&format!(", re-run of {original}"));
        }
        line.push_str("] ");
    }
    let reads: Vec<String> = children
        .iter()
        .map(|child| format!("ofa task show {}", child.id))
        .collect();
    let what = if children.len() == 1 {
        "the report"
    } else {
        "the reports"
    };
    line.push_str(&format!("Read {what} with: {}", reads.join("; ")));
    line
}

/// Delivers what is owed to parents whose agent is idle, at most one line
/// per parent per pass, and marks each child's notice once its line is
/// typed. Blocks.
pub(super) fn deliver(
    env: &Env<'_>,
    store: &mut Store,
    observed: &Observed,
    now: Instant,
    pace: &mut Pace,
) -> Result<()> {
    let _held = DELIVERING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut owed: BTreeMap<i64, Vec<Task>> = BTreeMap::new();
    for child in store.undelivered_notices()? {
        if let Some(parent) = child.parent_id {
            owed.entry(parent).or_default().push(child);
        }
    }
    pace.parents.retain(|parent, sent| {
        owed.contains_key(parent)
            || sent
                .last
                .is_some_and(|last| now.saturating_duration_since(last) < FORGET)
    });
    for (parent_id, children) in owed {
        // Its agent is being restarted under another profile.
        if super::switch::Switching::active(env.ledger, parent_id) {
            continue;
        }
        // Read as gone, an unreadable parent would lose its notices.
        let parent = match store.task(parent_id) {
            Ok(parent) => parent,
            Err(error) => {
                tracing::warn!(%error, task = parent_id, "Could not read a task owed notices");
                continue;
            }
        };
        match delivery(parent.as_ref(), observed) {
            Delivery::Hold => {}
            Delivery::Discard => {
                for child in &children {
                    if let Err(error) = store.mark_notice_delivered(child.id) {
                        tracing::warn!(%error, task = child.id, "Could not mark a task notice delivered");
                    }
                }
            }
            Delivery::Send => {
                let Some(parent) = parent else { continue };
                if !pace.take(parent_id, now) {
                    continue;
                }
                let children = &children[..children.len().min(MAX_PER_LINE)];
                if let Err(error) = send(env, &parent, &line(children)) {
                    tracing::warn!(%error, task = parent_id, "Could not tell a task its sub-tasks ended");
                    continue;
                }
                // Typed: each is marked, even when another cannot be, so
                // none of the line is typed again for that one's sake.
                for child in children {
                    if let Err(error) = store.mark_notice_delivered(child.id) {
                        tracing::warn!(%error, task = child.id, "Could not mark a task notice delivered");
                    }
                }
            }
        }
    }
    Ok(())
}

impl super::Caller {
    /// Takes the notices owed to the caller's task for its sub-tasks that
    /// ended, or for sub-task `id` only, and marks them delivered, so no pass
    /// types them: what `ofa task wait` hands back. Holds [`DELIVERING`] as a
    /// pass does. Marks nothing once `listening` says the caller stopped
    /// waiting. A notice that cannot be marked stays owed and is left out.
    /// Sub-task `id` whose notice was delivered before is returned as is.
    pub(crate) fn take_notices(
        &self,
        env: &Env<'_>,
        id: Option<i64>,
        listening: impl Fn() -> bool,
    ) -> Result<Vec<Task>> {
        let mut store = env.store()?;
        let parent = self.task(&store)?;
        if let Some(id) = id {
            let child = store
                .task(id)?
                .filter(|child| child.parent_id == Some(parent.id))
                .ok_or(Error::NotFound { id })?;
            // Handed out already (typed, or taken by an earlier wait), so it
            // ended: said at once rather than waited for in vain.
            if child.notice_delivered {
                return Ok(vec![child]);
            }
        }
        let _held = DELIVERING.lock().unwrap_or_else(PoisonError::into_inner);
        if !listening() {
            return Ok(Vec::new());
        }
        let mut taken = Vec::new();
        for child in store.undelivered(parent.id)? {
            if id.is_some_and(|id| id != child.id) {
                continue;
            }
            match store.mark_notice_delivered(child.id) {
                Ok(true) => taken.push(child),
                Ok(false) => {}
                Err(error) => {
                    tracing::warn!(%error, task = child.id, "Could not mark a task notice delivered");
                }
            }
        }
        Ok(taken)
    }
}

/// Types `line` into `parent`'s pane, giving up after
/// [`STALL`](super::report::STALL) of silence.
fn send(env: &Env<'_>, parent: &Task, line: &str) -> Result<()> {
    let pane = parent
        .pane
        .as_deref()
        .ok_or(Error::NotLaunched { id: parent.id })?;
    let host = env.host(&target_at(
        parent.host.as_deref(),
        parent.session.as_deref(),
    ))?;
    let call = Host::herdr_line(&["agent", "prompt", pane, line]);
    host.capture_within(&call, super::report::STALL, env.cancelled)
        .map_err(|source| Error::Script {
            operation: "Typing the task notice",
            source,
        })?;
    Ok(())
}
