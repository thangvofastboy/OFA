//! `timeline RUN`, answered by this process from herdr-vgui's ledger, so it
//! works whether or not the app runs.
use super::Output;
use crate::{
    ledger::{self, Entry, Query, Store},
    orchestrator::Repository,
};
use serde::Serialize;
use std::{fmt::Write as _, path::Path};
use uuid::Uuid;

#[derive(Serialize)]
struct Timeline<'a> {
    run: &'a str,
    repo: Option<Uuid>,
    branch: Option<&'a str>,
    review: Option<ledger::ReviewState>,
    entries: &'a [Entry],
    /// The `--after` that continues past these entries.
    next: Option<i64>,
}

/// `run`'s entries; `repo`, a checkout, narrows them to its repository.
pub(crate) fn timeline(
    run: &str,
    repo: Option<&Path>,
    after: Option<i64>,
    limit: usize,
) -> crate::Result<Output> {
    let path = ledger::path().ok_or(crate::Error::MissingStateRoot)?;
    let repo = repo
        .map(|checkout| {
            super::super::tabs::git_common_dir(checkout)
                .map(|common| Repository::Local(common).id())
        })
        .transpose()?;
    read(&path, run, repo, after, limit)
}

pub(super) fn read(
    path: &Path,
    run: &str,
    repo: Option<Uuid>,
    after: Option<i64>,
    limit: usize,
) -> crate::Result<Output> {
    let query = Query {
        repo,
        run: run.to_owned(),
        after,
        limit,
    };
    let (entries, meta) = match Store::open_read(path)? {
        Some(store) => (store.timeline(&query)?, store.meta(repo, run)?),
        None => (Vec::new(), None),
    };
    let data = Timeline {
        run,
        repo: meta.as_ref().map(|meta| meta.repo).or(repo),
        branch: meta.as_ref().and_then(|meta| meta.meta.branch.as_deref()),
        review: meta.as_ref().map(|meta| meta.review),
        next: entries.last().map(|entry| entry.seq).or(after),
        entries: &entries,
    };
    if entries.is_empty() {
        let text = match after {
            Some(after) => format!("No timeline entries for run {run} after {after}"),
            None => format!("No timeline entries for run {run}"),
        };
        return Ok(Output::data(text, &data)?.nothing());
    }
    Output::data(text(&data), &data)
}

fn text(timeline: &Timeline<'_>) -> String {
    let mut text = format!("run {}", timeline.run);
    if let Some(branch) = timeline.branch {
        let _ = write!(text, "  branch {branch}");
    }
    if let Some(review) = timeline.review {
        let _ = write!(text, "  review {review}");
    }
    for entry in timeline.entries {
        let at = entry
            .at
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M:%S");
        let _ = write!(
            text,
            "\n{:>6}  {at}  {:<14}  {:<6}",
            entry.seq, entry.kind, entry.actor
        );
        if let Some(summary) = entry.summary() {
            let _ = write!(text, "  {summary}");
        }
    }
    text
}

#[cfg(test)]
mod tests;
