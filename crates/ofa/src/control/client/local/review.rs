//! `review verdict`, answered by this process: a reviewer agent's verdict on
//! a run, checked by the policy and written to OFA's ledger, so it
//! works whether or not the app runs. The caller is the agent of the run
//! whose worktree holds its current directory, when it runs in a Herdr pane
//! (`HERDR_PANE_ID`); otherwise it acts as the user.
use super::{Output, company::Places};
use crate::{
    company::Company,
    control::{ErrorCode, client::printable},
    ledger::{self, NewEntry, Store, StoredMeta, Subject, TimelineKind, excerpt, transition},
    orchestrator::Repository,
    policy::{self, Actor, Intent, Verdict},
};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

/// What the command asks for.
pub(super) struct Request<'a> {
    pub(super) verdict: Verdict,
    pub(super) run: &'a str,
    /// `--repo`: the repository's UUID and main checkout.
    pub(super) repo: Option<(Uuid, PathBuf)>,
    pub(super) note: Option<&'a str>,
}

/// Who asks: whether from a Herdr pane, and from which directory.
pub(super) struct Caller {
    pub(super) pane: bool,
    pub(super) cwd: Option<PathBuf>,
}

#[derive(Serialize)]
struct Recorded<'a> {
    run: &'a str,
    repo: Uuid,
    verdict: &'static str,
    review: ledger::ReviewState,
    actor: String,
    company: &'a str,
}

pub(in crate::control::client) fn verdict(
    verdict: Verdict,
    run: &str,
    repo: Option<&Path>,
    note: Option<&str>,
    context: &crate::control::Context,
) -> crate::Result<Output> {
    let path = ledger::path().ok_or(crate::Error::MissingStateRoot)?;
    let repo = repo.map(repository).transpose()?;
    let caller = Caller {
        pane: context.env("HERDR_PANE_ID").is_some(),
        cwd: context
            .base_dir()
            .ok()
            .map(|dir| std::fs::canonicalize(&dir).unwrap_or(dir)),
    };
    let request = Request {
        verdict,
        run,
        repo,
        note,
    };
    write(&path, &Places::find()?, &request, &caller, |folder| {
        repository(folder).ok()
    })
}

/// The UUID and main checkout of the repository `folder` is in.
fn repository(folder: &Path) -> crate::Result<(Uuid, PathBuf)> {
    let common = super::super::tabs::git_common_dir(folder)?;
    let main = policy::main_checkout(&common.to_string_lossy());
    Ok((Repository::Local(common).id(), main))
}

/// Records `request`'s verdict in the ledger at `path` once the policy
/// allows it; `repository_of` finds the repository a folder is in.
pub(super) fn write(
    path: &Path,
    places: &Places,
    request: &Request<'_>,
    caller: &Caller,
    repository_of: impl Fn(&Path) -> Option<(Uuid, PathBuf)>,
) -> crate::Result<Output> {
    let not_found = || crate::Error::ControlRejected {
        code: ErrorCode::NotFound,
        message: format!(
            "No run {} in OFA's ledger; `ofa orchestrator` lists runs",
            printable(request.run, 64)
        ),
    };
    let read = Store::open_read(path)?.ok_or_else(not_found)?;
    let target = read
        .meta(request.repo.as_ref().map(|(id, _)| *id), request.run)?
        .ok_or_else(not_found)?;
    let calling = calling_run(&read, caller)?;
    drop(read);
    let own_run = calling
        .as_ref()
        .is_some_and(|(repo, run, _)| *repo == target.repo && run == request.run);
    let actor = calling
        .as_ref()
        .and_then(|(_, _, meta)| meta.meta.member_id.clone())
        .map_or(Actor::User, Actor::Member);
    let company = company(places, &target)?;
    // The repository the run is in, by whichever of these is a checkout of it.
    let repo_path = [
        request.repo.as_ref().map(|(_, main)| main.clone()),
        target.meta.worktree.as_ref().map(PathBuf::from),
        caller.cwd.clone(),
    ]
    .into_iter()
    .flatten()
    .find_map(|folder| {
        repository_of(&folder)
            .filter(|(id, _)| *id == target.repo)
            .map(|(_, main)| main)
    });
    let subject = Subject::Run {
        repo: target.repo,
        run: request.run.to_owned(),
    };
    let context = policy::Context {
        company: Arc::new(company),
        home: crate::config::home().ok(),
        own_run,
        repo_path,
        review: Some(target.review),
        subject: Some(subject.clone()),
        ..policy::Context::default()
    };
    let mut store = Store::open(path)?;
    let mut failed = None;
    let outcome = policy::check_with(
        &context,
        &actor,
        Intent::Review(request.verdict),
        |subject, entry| {
            failed = store.append(&subject, &entry, None).err();
        },
    );
    if let Some(error) = failed {
        tracing::warn!(%error, "Cannot record a denied verdict");
    }
    let grant = outcome?;
    let review = transition(target.review, request.verdict.event()).map_err(|refused| {
        crate::Error::ControlRejected {
            code: ErrorCode::InvalidRequest,
            message: refused.to_string(),
        }
    })?;
    let mut payload = serde_json::json!({ "verdict": request.verdict.stored() });
    if let Some(note) = request.note.map(str::trim).filter(|note| !note.is_empty()) {
        payload["note"] = excerpt(note).into();
    }
    let entry = NewEntry::now(TimelineKind::ReviewVerdict, &grant.actor().name(), payload);
    store.append(&subject, &entry, None)?;
    let recorded = Recorded {
        run: request.run,
        repo: target.repo,
        verdict: request.verdict.key(),
        review,
        actor: grant.actor().name(),
        company: grant.company(),
    };
    let text = format!("Run {}: review is now {review}", printable(request.run, 64));
    Output::data(text, &recorded)
}

/// The run the caller's agent works in: the one whose worktree holds its
/// directory, the deepest when worktrees nest. Only a Herdr pane has one.
fn calling_run(
    store: &Store,
    caller: &Caller,
) -> crate::Result<Option<(Uuid, String, StoredMeta)>> {
    let Some(cwd) = caller.cwd.as_deref().filter(|_| caller.pane) else {
        return Ok(None);
    };
    let Some(worktree) = store
        .worktrees()?
        .into_iter()
        .filter(|worktree| cwd.starts_with(&worktree.path))
        .max_by_key(|worktree| worktree.path.len())
    else {
        return Ok(None);
    };
    let meta = store.meta(Some(worktree.repo), &worktree.run)?;
    Ok(meta.map(|meta| (worktree.repo, worktree.run, meta)))
}

/// The company the run was dispatched for, else the chosen one.
fn company(places: &Places, target: &StoredMeta) -> crate::Result<Company> {
    places.company(target.meta.company.as_deref())
}

#[cfg(test)]
mod tests;
