//! `cost`, answered by this process from OFA's ledger, so it works
//! whether or not the app runs.
use super::Output;
use crate::{
    ledger::{self, CostFilter, CostTotals, ModelCost, RunCost, Store},
    orchestrator::Repository,
};
use chrono::{DateTime, Local, NaiveDate, NaiveTime, Utc};
use serde::Serialize;
use std::{fmt::Write as _, path::Path};
use uuid::Uuid;

/// The most models and runs listed.
const MAX_ROWS: usize = 50;
/// The host column of this machine's runs; others name their SSH host.
const LOCAL_HOST: &str = "local";

#[derive(Serialize)]
struct Report<'a> {
    /// Always true: list-price estimates, not invoices.
    estimate: bool,
    since: Option<NaiveDate>,
    repo: Option<Uuid>,
    run: Option<&'a str>,
    total: &'a CostTotals,
    total_usd: f64,
    models: &'a [ModelCost],
    runs: &'a [RunCost],
}

/// Spend in `run`, `repo`'s repository (a checkout), and from `since`.
pub(crate) fn cost(
    run: Option<&str>,
    repo: Option<&Path>,
    since: Option<NaiveDate>,
) -> crate::Result<Output> {
    let path = ledger::path().ok_or(crate::Error::MissingStateRoot)?;
    let repo = repo
        .map(|checkout| {
            super::super::tabs::git_common_dir(checkout)
                .map(|common| Repository::Local(common).id())
        })
        .transpose()?;
    read(&path, run, repo, since)
}

pub(super) fn read(
    path: &Path,
    run: Option<&str>,
    repo: Option<Uuid>,
    since: Option<NaiveDate>,
) -> crate::Result<Output> {
    let filter = CostFilter {
        host: None,
        repo,
        run: run.map(str::to_owned),
        since: since.map(local_midnight),
    };
    let (total, models, runs) = match Store::open_read(path)? {
        Some(store) => (
            store.cost_totals(&filter)?,
            store.cost_by_model(&filter, MAX_ROWS)?,
            store.cost_by_run(&filter, MAX_ROWS)?,
        ),
        None => (CostTotals::default(), Vec::new(), Vec::new()),
    };
    let report = Report {
        estimate: true,
        since,
        repo,
        run,
        total: &total,
        total_usd: total.cost_micro_usd as f64 / 1e6,
        models: &models,
        runs: &runs,
    };
    if total.samples == 0 {
        return Ok(Output::data("No agent spend recorded", &report)?.nothing());
    }
    Output::data(text(&report), &report)
}

/// The UTC instant local `day` starts.
fn local_midnight(day: NaiveDate) -> DateTime<Utc> {
    day.and_time(NaiveTime::MIN)
        .and_local_timezone(Local)
        .earliest()
        .map_or_else(|| day.and_time(NaiveTime::MIN).and_utc(), |at| at.to_utc())
}

fn text(report: &Report<'_>) -> String {
    let mut text = String::from("Estimated spend (list prices, agent transcripts)");
    if let Some(since) = report.since {
        let _ = write!(text, "  since {since}");
    }
    if let Some(run) = report.run {
        let _ = write!(text, "  run {run}");
    }
    let _ = write!(text, "\ntotal  {}", amount(report.total));
    let tokens = &report.total.tokens;
    let _ = write!(
        text,
        "  (in {}, out {}, cache read {}, cache write {})",
        crate::cost::tokens(tokens.input),
        crate::cost::tokens(tokens.output),
        crate::cost::tokens(tokens.cache_read),
        crate::cost::tokens(tokens.cache_write),
    );
    text.push_str("\nmodels");
    for model in report.models {
        let _ = write!(text, "\n  {:<32}  {}", model.model, amount(&model.totals));
    }
    if report.run.is_none() {
        text.push_str("\nruns");
        for run in report.runs {
            let name = run.run.as_deref().unwrap_or("unattributed");
            let host = run.host.as_deref().unwrap_or(LOCAL_HOST);
            let branch = run.branch.as_deref().unwrap_or("");
            let _ = write!(
                text,
                "\n  {name:<36}  {host:<20}  {branch:<24}  {}",
                amount(&run.totals)
            );
        }
    }
    text
}

fn amount(totals: &CostTotals) -> String {
    format!(
        "{:>9}  {:>7} tokens",
        crate::cost::usd(totals.cost_micro_usd),
        crate::cost::tokens(totals.tokens.total())
    )
}

#[cfg(test)]
mod tests;
