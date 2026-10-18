//! The optional pre-push guard (docs/multi-agent.md, phase 9): with
//! `[guard] pre_push = true` in a company file, or in one repository's
//! rule, every worktree of an agent run OFA dispatched on this machine gets
//! a managed `pre-push` hook refusing pushes to the company's protected
//! branches unless the run's member may push them ([`check`]).
//!
//! The hook lives in the worktree's own Git directory and is enabled with a
//! worktree-scoped `core.hooksPath` ([`git`]), so the repository's shared
//! `hooks` and the user's other checkouts are untouched, and Git removes it
//! with the worktree. It is installed when a run is dispatched and kept in
//! step by a background thread ([`install`]), which also removes it once
//! the setting is turned off. A hook is advisory: an agent can skip it with
//! `git push --no-verify`, so GitHub branch protection stays the real
//! barrier.

pub(crate) mod check;
mod error;
pub(crate) mod git;
pub(crate) mod hook;
pub(crate) mod patterns;
mod status;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub use error::{Error, Result};
pub(crate) use status::{Row, status};

use crate::{
    company::{self, Company, RepoRef},
    ledger::Store,
    orchestrator::Repository,
};
use std::{
    path::{Path, PathBuf},
    thread,
    time::Duration,
};
use uuid::Uuid;

/// How often the worktrees' guards are brought in step with the companies.
const CADENCE: Duration = Duration::from_secs(60);
/// The wait before the first pass, so it stays out of startup's way.
const FIRST_PASS: Duration = Duration::from_secs(15);
/// The newest run worktrees one pass looks at.
const MAX_WORKTREES: usize = 64;

/// The run a worktree belongs to, as the ledger and a dispatch know it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunRef {
    pub(crate) company: Option<String>,
    pub(crate) member: Option<String>,
    /// The repository's UUID, when the caller knows it as the ledger does.
    pub(crate) repo: Option<Uuid>,
    pub(crate) run: String,
}

/// What bringing one worktree in step did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Applied {
    Installed,
    Unchanged,
    Removed,
    /// The guard is off for the worktree and nothing was installed.
    Off,
}

/// Where companies and the home directory are, for deciding.
#[derive(Clone, Debug, Default)]
pub(crate) struct Places {
    /// The company files' directory; `None` leaves only the implicit one.
    pub(crate) companies: Option<PathBuf>,
    pub(crate) home: Option<PathBuf>,
    /// The `ofa` executable the hook asks; `None` leaves it to decide alone.
    pub(crate) ofa: Option<PathBuf>,
}

impl Places {
    /// The app's own places.
    pub(crate) fn find() -> Self {
        Self {
            companies: company::directory().ok(),
            home: crate::config::home().ok(),
            ofa: std::env::current_exe().ok(),
        }
    }

    /// The company `slug` names; the implicit one for none or `default`.
    pub(crate) fn company(&self, slug: Option<&str>) -> Result<Company> {
        let Some(slug) = slug.filter(|slug| *slug != company::DEFAULT_SLUG) else {
            return Ok(Company::implicit());
        };
        let Some(dir) = &self.companies else {
            return Ok(Company::implicit());
        };
        company::load_file(&company::file(dir, slug)).map_err(|source| Error::Company {
            slug: slug.to_owned(),
            source: Box::new(source),
        })
    }
}

/// Installs, refreshes, or removes the guard of the run worktree at
/// `worktree` as its company's current setting asks. Blocks on Git.
pub(crate) fn apply(worktree: &Path, run: &RunRef, places: &Places) -> Result<Applied> {
    let company = places.company(run.company.as_deref())?;
    // Most companies never turn the guard on: skip Git for a worktree that
    // cannot hold one.
    if !guards_anywhere(&company) && !maybe_guarded(worktree) {
        return Ok(Applied::Off);
    }
    let layout = git::layout(worktree)?;
    let common = layout.common_dir.to_string_lossy().into_owned();
    let main = crate::policy::main_checkout(&common);
    let remote = git::origin(&layout)?;
    let rule = company.repo_rule(
        &RepoRef {
            path: Some(&main),
            remote: remote.as_deref(),
        },
        places.home.as_deref(),
    );
    if !company::pre_push(&company, rule) {
        return Ok(if git::uninstall(&layout)? {
            Applied::Removed
        } else {
            Applied::Off
        });
    }
    let settings = hook::Settings {
        version: hook::Settings::VERSION,
        company: company.slug.clone(),
        member: run.member.clone(),
        repo: run
            .repo
            .unwrap_or_else(|| Repository::Local(layout.common_dir.clone()).id()),
        repo_path: main,
        repo_remote: remote,
        run: run.run.clone(),
        protected: rule
            .map(|rule| rule.protected.iter().map(|glob| glob.0.clone()).collect())
            .unwrap_or_default(),
        scope: check::scope_of(&company, run.member.as_deref())
            .key()
            .to_owned(),
    };
    let files = hook::files(
        &settings,
        places.ofa.as_deref(),
        &layout.shared_hooks(),
        &git::shared_hooks(&layout),
    )
    .map_err(Error::EncodeSettings)?;
    Ok(if git::install(&layout, &files)? {
        Applied::Installed
    } else {
        Applied::Unchanged
    })
}

/// Whether `company` or any of its repositories turns the guard on.
fn guards_anywhere(company: &Company) -> bool {
    company.guard.pre_push == Some(true)
        || company
            .repos
            .iter()
            .any(|rule| rule.guard.pre_push == Some(true))
}

/// Whether the linked worktree at `worktree` may hold a managed hook
/// directory, read from its `.git` file without running Git; true when
/// that cannot be told.
fn maybe_guarded(worktree: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(worktree.join(".git")) else {
        return !worktree.join(".git").is_dir();
    };
    match text.trim().strip_prefix("gitdir:") {
        Some(dir) => worktree.join(dir.trim()).join(git::DIRECTORY).exists(),
        None => true,
    }
}

/// Guards a run's new worktree right after its dispatch, on the dispatch's
/// own worker thread, so its agent never pushes unguarded. A refusal, such
/// as a hooks path the user set, is logged and shown by `ofa guard
/// status`; the run goes on.
pub(crate) fn install_for_dispatch(run: &RunRef, worktree: &Path) {
    match apply(worktree, run, &Places::find()) {
        Ok(Applied::Installed) => tracing::info!(run = run.run, "Installed the push guard"),
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, run = run.run, "No push guard for this run"),
    }
}

/// Starts the thread keeping run worktrees' guards in step with their
/// companies. Only the normal app calls it, after the ledger's install.
pub(crate) fn install() {
    let Some(path) = crate::ledger::path() else {
        return;
    };
    let spawned = thread::Builder::new()
        .name("herdr-guard".into())
        .spawn(move || {
            thread::sleep(FIRST_PASS);
            loop {
                pass(&path, &Places::find());
                thread::sleep(CADENCE);
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "The push guard is not kept in step");
    }
}

/// One pass over the newest run worktrees on this machine.
pub(crate) fn pass(ledger: &Path, places: &Places) {
    let runs = match runs(ledger, MAX_WORKTREES) {
        Ok(runs) => runs,
        Err(error) => {
            tracing::debug!(%error, "Cannot read run worktrees for the push guard");
            return;
        }
    };
    for (worktree, run) in runs {
        if !worktree.is_dir() {
            continue;
        }
        match apply(&worktree, &run, places) {
            Ok(Applied::Installed) => tracing::info!(run = run.run, "Push guard installed"),
            Ok(Applied::Removed) => tracing::info!(run = run.run, "Push guard removed"),
            Ok(Applied::Unchanged | Applied::Off) => {}
            Err(error) => tracing::debug!(%error, run = run.run, "Push guard not applied"),
        }
    }
}

/// The newest run worktrees on this machine the ledger at `path` knows,
/// at most `limit`, with their runs.
pub(crate) fn runs(path: &Path, limit: usize) -> Result<Vec<(PathBuf, RunRef)>> {
    let Some(store) = Store::open_read(path)? else {
        return Ok(Vec::new());
    };
    let mut runs = Vec::new();
    for worktree in store.worktrees()?.into_iter().take(limit) {
        let meta = store.meta(Some(worktree.repo), &worktree.run)?;
        let (company, member) = meta
            .map(|meta| (meta.meta.company, meta.meta.member_id))
            .unwrap_or_default();
        runs.push((
            PathBuf::from(&worktree.path),
            RunRef {
                company,
                member,
                repo: Some(worktree.repo),
                run: worktree.run,
            },
        ));
    }
    Ok(runs)
}
