//! The newest task trees read together, as the Tasks tab shows them: four
//! statements in one read snapshot however many roots there are, rather
//! than several per root and per task.
use super::{
    COLUMNS, LIMIT_COLUMNS, Limits, MAX_TASKS_PER_ROOT, Result, Store, Task, TaskState,
    limits_from_row, task_from_row,
};
use rusqlite::params;
use std::collections::{HashMap, HashSet};

/// The ids of the newest roots, at most `?1`.
const ROOTS: &str = "SELECT id FROM tasks WHERE parent_id IS NULL ORDER BY id DESC LIMIT ?1";

/// One root's tree and what the Tasks tab shows beside it.
#[derive(Debug, Default)]
pub(crate) struct TreeRead {
    pub(crate) root: i64,
    /// The root and every task under it, oldest first, at most
    /// [`MAX_TASKS_PER_ROOT`], as [`Store::tasks_of_root`] reads them.
    pub(crate) tasks: Vec<Task>,
    pub(crate) limits: Option<Limits>,
    pub(crate) paused: bool,
    /// The tree's tasks that a task not denied re-runs, as
    /// [`Store::retried`] finds them.
    pub(crate) retried: HashSet<i64>,
}

impl Store {
    /// The newest roots' trees, newest first, at most `limit` (and never
    /// more than [`MAX_TASKS_PER_ROOT`]).
    pub(crate) fn trees(&self, limit: usize) -> Result<Vec<TreeRead>> {
        let limit = limit.min(MAX_TASKS_PER_ROOT) as i64;
        let snapshot = self.connection.unchecked_transaction()?;
        let mut trees = {
            let mut statement = snapshot.prepare_cached(ROOTS)?;
            let rows = statement.query_map(params![limit], |row| row.get::<_, i64>(0))?;
            rows.map(|root| {
                Ok(TreeRead {
                    root: root?,
                    ..TreeRead::default()
                })
            })
            .collect::<Result<Vec<_>>>()?
        };
        let place: HashMap<i64, usize> = trees
            .iter()
            .enumerate()
            .map(|(place, tree)| (tree.root, place))
            .collect();
        {
            let mut statement = snapshot.prepare_cached(&format!(
                "SELECT {COLUMNS} FROM (SELECT *, ROW_NUMBER() OVER \
                 (PARTITION BY root_id ORDER BY id) AS place FROM tasks \
                 WHERE root_id IN ({ROOTS})) WHERE place <= ?2 ORDER BY id"
            ))?;
            let rows = statement.query_map(params![limit, MAX_TASKS_PER_ROOT as i64], |row| {
                Ok(task_from_row(row))
            })?;
            for task in rows {
                let task = task??;
                if let Some(tree) = tree_of(&mut trees, &place, task.root_id) {
                    tree.tasks.push(task);
                }
            }
        }
        {
            let mut statement = snapshot.prepare_cached(&format!(
                "SELECT root_id, paused, {LIMIT_COLUMNS} FROM task_limits \
                 WHERE root_id IN ({ROOTS})"
            ))?;
            let rows = statement.query_map(params![limit], |row| {
                Ok((
                    row.get::<_, i64>("root_id")?,
                    row.get::<_, bool>("paused")?,
                    limits_from_row(row),
                ))
            })?;
            for row in rows {
                let (root, paused, limits) = row?;
                let limits = limits?;
                if let Some(tree) = tree_of(&mut trees, &place, root) {
                    tree.paused = paused;
                    tree.limits = Some(limits);
                }
            }
        }
        {
            // A re-run is always in its task's tree.
            let mut statement = snapshot.prepare_cached(&format!(
                "SELECT root_id, retry_of FROM tasks WHERE root_id IN ({ROOTS}) \
                 AND retry_of IS NOT NULL AND state != ?2"
            ))?;
            let rows = statement.query_map(params![limit, TaskState::Denied.as_str()], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })?;
            for row in rows {
                let (root, of) = row?;
                if let Some(tree) = tree_of(&mut trees, &place, root) {
                    tree.retried.insert(of);
                }
            }
        }
        Ok(trees)
    }
}

/// The tree of root `root` among `trees`, placed by root as `place` says.
fn tree_of<'a>(
    trees: &'a mut [TreeRead],
    place: &HashMap<i64, usize>,
    root: i64,
) -> Option<&'a mut TreeRead> {
    place.get(&root).and_then(|&at| trees.get_mut(at))
}
