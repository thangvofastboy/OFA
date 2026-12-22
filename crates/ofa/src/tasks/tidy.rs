//! Cleaning up a task tree's worktrees, from the Tasks tab's dialog: the
//! checkouts of `done` and `cancelled` tasks whose work Git proves merged.
//! `failed` and `finished_unreported` tasks keep theirs for inspection.
//!
//! Each row reuses `merged_cleanup`'s local probe and refusals, and is
//! judged again just before its removal. The removal is `herdr worktree
//! remove` without `--force` or `--trust-repository`, so the daemon itself
//! refuses a checkout that gained files and runs no repository script.
//! Herdr forgets a workspace once its last pane exits; such a checkout is
//! removed with `git worktree remove`, also without `--force`, so Git
//! refuses one that is dirty or locked. Nothing here ever retries with force.
use super::{Env, Error, Result};
use crate::ledger::{Store, Task, TaskState, TimelineKind, actor};
use crate::merged_cleanup::{self, Skip};
use crate::orchestrator::{host_snapshot, target_at};
use crate::pull_request::Input;
use crate::teleport::Host;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// The Git reads of one ancestry check, as `merged_cleanup` bounds its probe.
const CHECK_DEADLINE: Duration = Duration::from_secs(15);
/// Git's removal of a checkout whose workspace Herdr no longer lists.
const REMOVE_DEADLINE: Duration = Duration::from_secs(60);

/// Why a task's worktree stays.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab's clean-up dialog reads it")
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kept {
    // keep-sorted start
    /// The checkout or its Git state could not be read.
    CheckFailed,
    /// Open task `by` names this one as its `after`, so it still starts
    /// from this branch.
    Needed { by: i64 },
    /// No commit of the tree's ancestors, `origin/HEAD`, `main` or `master`
    /// holds its head. A squash merge reads as not merged.
    NotMerged,
    /// It ran on an SSH host; only this machine's checkouts are checked.
    OnHost,
    /// `merged_cleanup`'s refusal for a merged checkout.
    Skipped(Skip),
    /// The ledger keeps no Herdr workspace for it.
    WorkspaceClosed,
    /// Herdr reused its workspace id for another checkout.
    WorkspaceMoved,
    // keep-sorted end
}

/// What the cleanup would do with a task's worktree.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab's clean-up dialog reads it")
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Kept(Kept),
    /// Merged and clean at `head`, the commit the user confirms.
    Removable {
        head: String,
    },
}

/// A `done` or `cancelled` task that still has a worktree.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab's clean-up dialog reads it")
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tidy {
    pub(crate) branch: Option<String>,
    pub(crate) id: i64,
    pub(crate) verdict: Verdict,
    pub(crate) worktree: String,
}

/// What became of one confirmed row.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab's clean-up dialog reads it")
)]
#[derive(Debug)]
pub(crate) enum Removed {
    /// Herdr or Git refused, or could not be reached; the ledger is
    /// unchanged.
    Failed(Error),
    /// It is no longer a `done` or `cancelled` task with a worktree in this
    /// tree.
    Gone,
    /// Judged again just before removal, it no longer qualifies.
    Kept(Kept),
    /// The checkout is removed and the ledger forgets it.
    Ok,
}

/// The `done` and `cancelled` tasks of root `root`'s tree that have a
/// worktree, oldest first, each judged as [`judge`] does. `busy` is true
/// while a live agent in the task's workspace is working or blocked.
/// Refused with `NotFound` or `NotRoot`. Blocks on the ledger and Git.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab's clean-up dialog calls it")
)]
pub(crate) fn scan(env: &Env<'_>, root: i64, busy: impl Fn(&Task) -> bool) -> Result<Vec<Tidy>> {
    let tree = tree(&env.store()?, root)?;
    Ok(tree
        .iter()
        .filter_map(|task| {
            let worktree = candidate(task)?;
            Some(Tidy {
                branch: task.branch.clone(),
                id: task.id,
                verdict: judge(env, &tree, task, &busy),
                worktree: worktree.to_owned(),
            })
        })
        .collect())
}

/// Removes the worktrees of `picked`'s `Removable` rows, scanned from root
/// `root`'s tree, one at a time. Each is judged again just before its
/// removal and removed only while still `Removable` at the head the user
/// confirmed (else `Skipped(HeadMoved)`). A workspace Herdr still lists
/// must be at its checkout (else `WorkspaceMoved`) and is removed through
/// Herdr; one it no longer lists has its checkout removed with Git. Other
/// rows are left out of the answer, as are those not reached once
/// `env.cancelled` is set. Refused with `NotFound` or `NotRoot`. Blocks on
/// the ledger, Git and `herdr`.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab's clean-up dialog calls it")
)]
pub(crate) fn remove(
    env: &Env<'_>,
    root: i64,
    picked: &[Tidy],
    busy: impl Fn(&Task) -> bool,
) -> Result<Vec<(i64, Removed)>> {
    let mut store = env.store()?;
    tree(&store, root)?;
    let mut removed = Vec::new();
    for row in picked {
        let Verdict::Removable { head } = &row.verdict else {
            continue;
        };
        if env.cancelled.load(Ordering::Relaxed) {
            break;
        }
        removed.push((
            row.id,
            remove_one(env, &mut store, root, row.id, head, &busy),
        ));
    }
    Ok(removed)
}

/// Judges task `task` of `tree` in the plan's order: on a host, without a
/// workspace, needed by an open task's `after`, its checkout unreadable,
/// not merged, then `merged_cleanup`'s dirty, ignored files, busy agent and
/// archive script. Blocks on Git.
pub(super) fn judge(
    env: &Env<'_>,
    tree: &[Task],
    task: &Task,
    busy: &impl Fn(&Task) -> bool,
) -> Verdict {
    match check(env, tree, task, busy) {
        Ok(head) => Verdict::Removable { head },
        Err(kept) => Verdict::Kept(kept),
    }
}

fn check(
    env: &Env<'_>,
    tree: &[Task],
    task: &Task,
    busy: &impl Fn(&Task) -> bool,
) -> std::result::Result<String, Kept> {
    if task.host.is_some() {
        return Err(Kept::OnHost);
    }
    if task.workspace.is_none() {
        return Err(Kept::WorkspaceClosed);
    }
    if let Some(by) = tree
        .iter()
        .find(|other| other.after_id == Some(task.id) && !other.state.is_terminal())
    {
        return Err(Kept::Needed { by: by.id });
    }
    let (Some(worktree), Some(branch)) = (&task.worktree, &task.branch) else {
        return Err(Kept::CheckFailed);
    };
    let input = Input {
        checkout: Some(worktree.clone()),
        repo_key: Some(task.repo.clone()),
        branch: branch.clone(),
    };
    let report = merged_cleanup::probe(&input, env.cancelled).map_err(|error| {
        tracing::warn!(%error, task = task.id, "Could not check a task's worktree");
        Kept::CheckFailed
    })?;
    if !merged(env, tree, task, &report.head) {
        return Err(Kept::NotMerged);
    }
    if report.dirty {
        return Err(Kept::Skipped(Skip::Dirty));
    }
    if report.ignored {
        return Err(Kept::Skipped(Skip::IgnoredFiles));
    }
    if busy(task) {
        return Err(Kept::Skipped(Skip::AgentBusy));
    }
    if report.archive {
        return Err(Kept::Skipped(Skip::ArchiveScript));
    }
    Ok(report.head)
}

/// Whether `head`, `task`'s checked-out commit, is its base (nothing was
/// committed) or an ancestor of a target in the repository's main checkout.
/// A target Git cannot read is passed over.
fn merged(env: &Env<'_>, tree: &[Task], task: &Task, head: &str) -> bool {
    if task
        .base
        .as_deref()
        .is_some_and(|base| base.eq_ignore_ascii_case(head))
    {
        return true;
    }
    let main = crate::policy::main_checkout(&task.repo);
    let main = main.to_string_lossy();
    let deadline = Instant::now() + CHECK_DEADLINE;
    let stop = || env.cancelled.load(Ordering::Relaxed);
    targets(tree, task).iter().any(|target| {
        crate::git::git(
            &main,
            &["merge-base", "--is-ancestor", head, target.as_str()],
            "check that a task's branch is merged",
            deadline,
            &stop,
        )
        .is_ok()
    })
}

/// The refs `task`'s work may be merged into, in order: the branch of each
/// ancestor in `tree`, nearest first, then `origin/HEAD`, `main` and
/// `master`.
fn targets(tree: &[Task], task: &Task) -> Vec<String> {
    let parent = |task: &Task| {
        task.parent_id
            .and_then(|id| tree.iter().find(|other| other.id == id))
    };
    // Bounded by the tree's size, so a malformed parent chain cannot loop.
    let mut targets: Vec<String> = std::iter::successors(parent(task), |task| parent(task))
        .take(tree.len())
        .filter_map(|ancestor| ancestor.branch.as_deref())
        .map(|branch| format!("refs/heads/{branch}"))
        .collect();
    targets.extend(
        [
            "refs/remotes/origin/HEAD",
            "refs/heads/main",
            "refs/heads/master",
        ]
        .map(str::to_owned),
    );
    targets
}

/// Root `root`'s tree, refusing an id that is missing or not a root.
fn tree(store: &Store, root: i64) -> Result<Vec<Task>> {
    let task = store.task(root)?.ok_or(Error::NotFound { id: root })?;
    if task.parent_id.is_some() {
        return Err(Error::NotRoot { id: root });
    }
    Ok(store.tasks_of_root(root)?)
}

/// `task`'s worktree, when it is one the cleanup lists.
fn candidate(task: &Task) -> Option<&str> {
    matches!(task.state, TaskState::Done | TaskState::Cancelled)
        .then_some(task.worktree.as_deref())
        .flatten()
}

/// Judges task `id` again from a fresh read of root `root`'s tree and, while
/// it is still `Removable` at `confirmed`, removes its worktree, forgets it
/// in the ledger and notes the removal in its timeline. Herdr removes it
/// while its snapshot lists the workspace at this checkout; Git removes it
/// once Herdr no longer lists the workspace at all.
fn remove_one(
    env: &Env<'_>,
    store: &mut Store,
    root: i64,
    id: i64,
    confirmed: &str,
    busy: &impl Fn(&Task) -> bool,
) -> Removed {
    let tree = match store.tasks_of_root(root) {
        Ok(tree) => tree,
        Err(error) => return Removed::Failed(error.into()),
    };
    let Some(task) = tree
        .iter()
        .find(|task| task.id == id && candidate(task).is_some())
    else {
        return Removed::Gone;
    };
    let head = match check(env, &tree, task, busy) {
        Ok(head) => head,
        Err(kept) => return Removed::Kept(kept),
    };
    if !head.eq_ignore_ascii_case(confirmed) {
        return Removed::Kept(Kept::Skipped(Skip::HeadMoved));
    }
    let Some(workspace) = task.workspace.as_deref() else {
        return Removed::Kept(Kept::WorkspaceClosed);
    };
    let Some(worktree) = task.worktree.as_deref() else {
        return Removed::Kept(Kept::CheckFailed);
    };
    let host = match env.host(&target_at(task.host.as_deref(), task.session.as_deref())) {
        Ok(host) => host,
        Err(error) => return Removed::Failed(error),
    };
    // Herdr reuses workspace ids, so the id must still name this checkout.
    let snapshot = match host_snapshot(&host, "Reading the workspaces", env.cancelled) {
        Ok(snapshot) => snapshot,
        Err(error) => return Removed::Failed(error.into()),
    };
    let Some(open) = snapshot.workspace(workspace) else {
        // Herdr may have reopened the checkout under another id; leave it to that workspace.
        let reopened = snapshot.workspaces.iter().any(|other| {
            other
                .worktree
                .as_ref()
                .is_some_and(|tree| same_checkout(&tree.checkout_path, worktree))
        });
        if reopened {
            return Removed::Kept(Kept::WorkspaceMoved);
        }
        return remove_with_git(store, task, &head, worktree);
    };
    if !open
        .worktree
        .as_ref()
        .is_some_and(|tree| same_checkout(&tree.checkout_path, worktree))
    {
        return Removed::Kept(Kept::WorkspaceMoved);
    }
    let line = Host::herdr_line(&["worktree", "remove", "--workspace", workspace]);
    if let Err(source) = host.capture(&line, env.cancelled) {
        return Removed::Failed(Error::Script {
            operation: "Removing the task's worktree",
            source,
        });
    }
    forget(
        store,
        task,
        serde_json::json!({ "head": head, "worktree": task.worktree }),
    )
}

/// Removes `task`'s checkout `worktree`, whose workspace Herdr has forgotten,
/// with `git worktree remove` from the repository's main checkout. Git
/// resolves the checkout itself, refuses a dirty or locked one and keeps the
/// branch.
fn remove_with_git(store: &mut Store, task: &Task, head: &str, worktree: &str) -> Removed {
    let main = crate::policy::main_checkout(&task.repo);
    // Not stopped by `env.cancelled`: killing Git midway leaves a half-removed
    // checkout that only fails its check. `remove` checks it between rows.
    let removal = crate::git::git(
        &main.to_string_lossy(),
        &["worktree", "remove", worktree],
        "remove a task's worktree",
        Instant::now() + REMOVE_DEADLINE,
        &|| false,
    );
    if let Err(error) = removal {
        return Removed::Failed(Error::Git(Box::new(error)));
    }
    forget(
        store,
        task,
        serde_json::json!({ "head": head, "via": "git", "worktree": task.worktree }),
    )
}

/// Forgets `task`'s removed worktree in the ledger and notes the removal,
/// with `payload`, in its timeline.
fn forget(store: &mut Store, task: &Task, payload: serde_json::Value) -> Removed {
    // The checkout is gone either way; a ledger that still names it only
    // offers a row whose check then fails.
    if let Err(error) = store.forget_worktree(task.id) {
        tracing::warn!(%error, task = task.id, "Could not forget a removed task worktree");
    }
    super::note(
        store,
        task,
        task.host.as_deref(),
        TimelineKind::TaskWorktreeRemoved,
        actor::USER,
        payload,
    );
    Removed::Ok
}

/// Whether `a` and `b` name the same existing directory. Only this
/// machine's tasks reach removal, so Herdr's path is a local one.
fn same_checkout(a: &str, b: &str) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}
