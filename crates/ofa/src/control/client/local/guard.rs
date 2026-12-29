//! `guard`, answered by this process: the push guard's state in a
//! repository's worktrees, and the decision the managed pre-push hook asks
//! for, which records a refusal straight into OFA's ledger, so both work
//! whether or not the app runs.
use super::Output;
use crate::{
    cli::control::GuardCommand,
    guard::{self, Places, check},
    ledger::{self, Store},
};
use serde::Serialize;
use std::{fmt::Write as _, io::Read, path::Path, sync::Arc};

pub(in crate::control::client) fn guard(
    command: GuardCommand,
    context: &crate::control::Context,
) -> crate::Result<Output> {
    match command {
        GuardCommand::Status { repo } => {
            let repo = match repo {
                Some(repo) => repo,
                None => context.base_dir().map_err(guard::Error::CurrentDirectory)?,
            };
            status(&repo, ledger::path().as_deref(), &Places::find())
        }
        GuardCommand::CheckPush { config } => {
            let mut input = String::new();
            std::io::stdin()
                .take(check::MAX_INPUT + 1)
                .read_to_string(&mut input)
                .map_err(guard::Error::ReadRefs)?;
            check_push(&config, &input, ledger::path().as_deref(), &Places::find())
        }
    }
}

#[derive(Serialize)]
struct Status<'a> {
    repo: &'a Path,
    worktrees: &'a [guard::Row],
}

pub(super) fn status(repo: &Path, ledger: Option<&Path>, places: &Places) -> crate::Result<Output> {
    let rows = guard::status(repo, ledger, places)?;
    let report = Status {
        repo,
        worktrees: &rows,
    };
    if rows.is_empty() {
        return Ok(Output::data("No linked worktrees in this repository", &report)?.nothing());
    }
    let mut text = String::from("Push guard (a hook: `git push --no-verify` skips it)");
    for row in &rows {
        let _ = write!(
            text,
            "\n  {:<10}  {:<8}  {:<24}  {}",
            row.state,
            if row.enabled { "on" } else { "off" },
            row.branch.as_deref().unwrap_or("-"),
            row.worktree.display(),
        );
        if let Some(run) = &row.run {
            let _ = write!(text, "  run {run}");
        }
        if let Some(detail) = &row.detail {
            let _ = write!(text, "\n      {detail}");
        }
    }
    Output::data(text, &report)
}

#[derive(Serialize)]
struct Allowed<'a> {
    allowed: bool,
    run: &'a str,
    branches: &'a [String],
}

/// Weighs the push `input` describes for the run `config` names. A
/// refusal is recorded in the ledger at `ledger` and fails with every
/// branch refused and why.
pub(super) fn check_push(
    config: &Path,
    input: &str,
    ledger: Option<&Path>,
    places: &Places,
) -> crate::Result<Output> {
    let settings = check::read_settings(config)?;
    let too_many = guard::Error::TooManyRefs {
        limit: check::MAX_REFS,
    };
    if input.len() as u64 > check::MAX_INPUT {
        return Err(too_many.into());
    }
    let branches = check::branches(input).ok_or(too_many)?;
    let company = match places.company(Some(&settings.company)) {
        Ok(company) => Some(Arc::new(company)),
        Err(error) => {
            eprintln!(
                "ofa guard: {}; deciding from the patterns written beside the hook",
                crate::company::describe(&error)
            );
            None
        }
    };
    let mut store: Option<Store> = None;
    let refusals = check::check(
        &settings,
        company,
        places.home.clone(),
        &branches,
        |subject, entry| {
            let Some(path) = ledger else {
                return;
            };
            if store.is_none() {
                store = Store::open(path).ok();
            }
            let recorded = store
                .as_mut()
                .map(|store| store.append(&subject, &entry, None));
            if !matches!(recorded, Some(Ok(_))) {
                tracing::warn!("Cannot record a refused push in the ledger");
            }
        },
    );
    if !refusals.is_empty() {
        return Err(guard::Error::Refused { refusals }.into());
    }
    Output::data(
        String::new(),
        &Allowed {
            allowed: true,
            run: &settings.run,
            branches: &branches,
        },
    )
}

#[cfg(test)]
mod tests;
