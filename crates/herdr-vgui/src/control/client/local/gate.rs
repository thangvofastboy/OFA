//! `gate status --run ID`, answered by this process from herdr-vgui's
//! ledger: where each quality gate of a run stands, as its timeline last
//! recorded it, whether or not the app runs.
use super::Output;
use crate::{
    gates::{self, GateKind, GateState},
    ledger::{self, MAX_ROWS, Query, Store, TimelineKind},
    orchestrator::Repository,
};
use serde::Serialize;
use std::{collections::BTreeMap, fmt::Write as _, path::Path};
use uuid::Uuid;

#[derive(Serialize)]
struct Status<'a> {
    run: &'a str,
    repo: Option<Uuid>,
    branch: Option<&'a str>,
    gates: BTreeMap<&'static str, GateState>,
}

pub(crate) fn gate_status(run: &str, repo: Option<&Path>) -> crate::Result<Output> {
    let path = ledger::path().ok_or(crate::Error::MissingStateRoot)?;
    let repo = repo
        .map(|checkout| {
            super::super::tabs::git_common_dir(checkout)
                .map(|common| Repository::Local(common).id())
        })
        .transpose()?;
    read(&path, run, repo)
}

pub(super) fn read(path: &Path, run: &str, repo: Option<Uuid>) -> crate::Result<Output> {
    let query = Query {
        repo,
        run: run.to_owned(),
        after: None,
        limit: MAX_ROWS,
    };
    let (entries, meta) = match Store::open_read(path)? {
        Some(store) => (store.timeline(&query)?, store.meta(repo, run)?),
        None => (Vec::new(), None),
    };
    let recorded = entries.iter().any(|entry| {
        matches!(
            entry.kind,
            TimelineKind::GateStarted
                | TimelineKind::GatePassed
                | TimelineKind::GateFailed
                | TimelineKind::GateError
                | TimelineKind::FixTaskCreated
        )
    });
    let status = Status {
        run,
        repo: meta.as_ref().map(|meta| meta.repo).or(repo),
        branch: meta.as_ref().and_then(|meta| meta.meta.branch.as_deref()),
        gates: GateKind::ALL
            .into_iter()
            .map(|kind| (kind.key(), gates::from_entries(&entries, kind)))
            .collect(),
    };
    if !recorded {
        let text = format!("No quality gate has run on run {run}");
        return Ok(Output::data(text, &status)?.nothing());
    }
    Output::data(text(&status), &status)
}

fn text(status: &Status<'_>) -> String {
    let mut text = format!("run {}", status.run);
    if let Some(branch) = status.branch {
        let _ = write!(text, "  branch {branch}");
    }
    for (gate, state) in &status.gates {
        let _ = write!(text, "\n{gate:<8}{}", state.key());
        match state {
            GateState::Running { round, max } | GateState::Fixing { round, max } => {
                let _ = write!(text, " (round {round} of {max})");
            }
            GateState::Passed { round, flaky } => {
                let _ = write!(text, " (round {round}");
                if *flaky > 0 {
                    let _ = write!(text, ", {flaky} flaky");
                }
                text.push(')');
            }
            GateState::Failed {
                round,
                max,
                findings,
            } => {
                let _ = write!(text, " (round {round} of {max}, {findings} findings)");
            }
            GateState::Error { reason } => {
                let _ = write!(text, ": {reason}");
            }
            GateState::Pending | GateState::Waiting => {}
        }
    }
    text
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
