//! `ofa guard status`: where the push guard stands in each linked worktree
//! of one repository, read from Git, the ledger, and the company files.
use super::{Places, Result, RunRef, git};
use crate::company::{self, RepoRef};
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// The most worktrees one status lists.
pub(crate) const MAX_ROWS: usize = 256;

/// One linked worktree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Row {
    pub(crate) worktree: PathBuf,
    pub(crate) branch: Option<String>,
    /// The OFA run working there, if one does.
    pub(crate) run: Option<String>,
    pub(crate) company: Option<String>,
    /// Whether the run's company turns the guard on for the repository.
    pub(crate) enabled: bool,
    /// `installed`, `absent`, `foreign` (the user's own hooks path), or
    /// `error`.
    pub(crate) state: &'static str,
    /// The user's hooks path, or why the worktree could not be read.
    pub(crate) detail: Option<String>,
}

/// The rows of the linked worktrees of the repository `repo` is in; runs
/// come from the ledger at `ledger`, when there is one.
pub(crate) fn status(repo: &Path, ledger: Option<&Path>, places: &Places) -> Result<Vec<Row>> {
    let layout = git::layout(repo)?;
    let runs: HashMap<PathBuf, RunRef> = match ledger {
        Some(ledger) => super::runs(ledger, usize::MAX)?
            .into_iter()
            .map(|(path, run)| (canonical(&path), run))
            .collect(),
        None => HashMap::new(),
    };
    let common = layout.common_dir.to_string_lossy().into_owned();
    let main = crate::policy::main_checkout(&common);
    let remote = git::origin(&layout)?;
    let mut rows = Vec::new();
    for (worktree, branch) in git::worktrees(&layout)?.into_iter().take(MAX_ROWS + 1) {
        if canonical(&worktree) == canonical(&main) {
            continue;
        }
        let run = runs.get(&canonical(&worktree));
        let enabled = run.is_some_and(|run| {
            places.company(run.company.as_deref()).is_ok_and(|found| {
                let rule = found.repo_rule(
                    &RepoRef {
                        path: Some(&main),
                        remote: remote.as_deref(),
                    },
                    places.home.as_deref(),
                );
                company::pre_push(&found, rule)
            })
        });
        let (state, detail) = match git::layout(&worktree).and_then(|found| git::state(&found)) {
            Ok(git::State::Foreign(path)) => ("foreign", Some(path)),
            Ok(state) => (state.key(), None),
            Err(error) => ("error", Some(company::describe(&error))),
        };
        rows.push(Row {
            worktree,
            branch,
            run: run.map(|run| run.run.clone()),
            company: run.and_then(|run| run.company.clone()),
            enabled,
            state,
            detail,
        });
        if rows.len() >= MAX_ROWS {
            break;
        }
    }
    Ok(rows)
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}
