//! What a task tree uses of its limits: the running and total counts
//! placement enforces, and what its agents spent as far as the cost scanner
//! has read their transcripts. Reads only the ledger: no Git, no `herdr`.
use super::{Env, Error, Result, repository_id, run_key};
use crate::ledger::{Store, Task};
use std::collections::HashMap;

/// A task tree's use of its limits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct TreeUsage {
    /// Sub-tasks holding a running slot, as `max_running` counts them.
    pub(crate) running: u32,
    /// Sub-tasks counted against `max_total`.
    pub(crate) total: u32,
    /// In millionths of a US dollar: the samples attributed to the tree's
    /// runs so far. Tasks launched before runs were recorded count nothing.
    pub(crate) spend_micro_usd: i64,
}

/// The usage of the tree task `id` belongs to; a root names its own.
/// Refused with `NotFound`. Blocks on the ledger.
#[cfg_attr(not(test), allow(dead_code, reason = "the Tasks tab reads it"))]
pub(crate) fn usage(env: &Env<'_>, id: i64) -> Result<TreeUsage> {
    let store = env.store()?;
    let root = store.task(id)?.ok_or(Error::NotFound { id })?.root_id;
    let tasks = store.tasks_of_root(root)?;
    tree_usage(&store, root, &tasks)
}

/// The usage of root `root`'s tree, whose tasks `tasks` are as
/// [`Store::tasks_of_root`] reads them, on an open ledger. Blocks.
pub(crate) fn tree_usage(store: &Store, root: i64, tasks: &[Task]) -> Result<TreeUsage> {
    let (running, total) = store.tree_counts(root)?;
    // A tree's tasks may run on different hosts, so their runs sit under
    // different repository ids.
    let mut runs: HashMap<uuid::Uuid, Vec<String>> = HashMap::new();
    for task in tasks {
        if let Some(repo) = repository_id(task.host.as_deref(), &task.repo) {
            runs.entry(repo).or_default().push(run_key(task.id));
        }
    }
    let mut spend_micro_usd = 0_i64;
    for (repo, runs) in &runs {
        spend_micro_usd = spend_micro_usd.saturating_add(store.spend_of_runs(*repo, runs)?);
    }
    Ok(TreeUsage {
        running,
        total,
        spend_micro_usd,
    })
}
