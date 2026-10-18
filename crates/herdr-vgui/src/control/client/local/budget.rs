//! `budget [status]`, answered by this process: the chosen company's spend
//! in its budget's current period, summed from herdr-vgui's ledger, against
//! its soft and hard budgets.
use super::{Output, company::Places};
use crate::{
    company::{self, BudgetState, Company},
    ledger,
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::path::Path;

#[derive(Serialize)]
struct Status<'a> {
    company: &'a str,
    name: &'a str,
    period: &'static str,
    since: DateTime<Utc>,
    /// Always true: list-price estimates of local transcripts.
    estimate: bool,
    spend_usd: f64,
    soft_usd: Option<f64>,
    hard_usd: Option<f64>,
    state: &'static str,
}

pub(in crate::control::client) fn budget() -> crate::Result<Output> {
    let path = ledger::path().ok_or(crate::Error::MissingStateRoot)?;
    let company = Places::find()?.company(None)?;
    let since = company::current_period_start(company.budgets.period);
    status(&path, &company, since)
}

/// `company`'s spend recorded in the ledger at `path` from `since`.
pub(super) fn status(
    path: &Path,
    company: &Company,
    since: DateTime<Utc>,
) -> crate::Result<Output> {
    let totals = ledger::read_company_cost(path, &company.slug, since)?;
    let spend = totals.cost_micro_usd as f64 / 1e6;
    let budgets = &company.budgets;
    let state = company::budget_state(budgets, Some(spend));
    let status = Status {
        company: &company.slug,
        name: company.display_name(),
        period: budgets.period.key(),
        since,
        estimate: true,
        spend_usd: spend,
        soft_usd: budgets.soft_usd,
        hard_usd: budgets.hard_usd,
        state: state.key(),
    };
    let limit = |label: &str, value: Option<f64>| {
        value.map_or_else(
            || format!("no {label} budget"),
            |value| format!("{label} ${value:.2}"),
        )
    };
    let text = format!(
        "{} ({}): ${spend:.2} est. since {} ({} budget)\n{}, {}: {}",
        status.name,
        status.company,
        since.with_timezone(&chrono::Local).format("%Y-%m-%d"),
        status.period,
        limit("soft", budgets.soft_usd),
        limit("hard", budgets.hard_usd),
        state_text(state),
    );
    let output = Output::data(text, &status)?;
    // A company without budgets has nothing to measure spend against.
    Ok(
        if budgets.soft_usd.is_none() && budgets.hard_usd.is_none() {
            output.nothing()
        } else {
            output
        },
    )
}

fn state_text(state: BudgetState) -> &'static str {
    match state {
        BudgetState::Unknown => "no budget set",
        BudgetState::Within => "within budget",
        BudgetState::OverSoft => "over the soft budget",
        BudgetState::OverHard => "at or over the hard budget; agents may not start new work",
    }
}

#[cfg(test)]
mod tests;
