//! What each company's runs spent in its budget's current period, summed
//! from the ledger's cost samples on the background executor and kept as a
//! GPUI global, so the sidebar, Settings, and `policy` read it without
//! touching the disk.
use super::{
    active,
    budget::current_period_start,
    model::{BudgetPeriod, Company},
};
use gpui::{App, Global};
use std::{collections::HashMap, path::Path, time::Duration};

/// How often spend is summed again; the cost scanner records about as often.
const REFRESH: Duration = Duration::from_secs(30);

/// Each company's spend by slug, in US dollars for its current period.
#[derive(Debug, Default)]
pub(crate) struct Spend {
    by_slug: HashMap<String, f64>,
}

impl Global for Spend {}

impl Spend {
    /// Starts summing spend for every company with a budget. Only the
    /// normal app calls it, after the ledger is installed.
    pub(crate) fn install(cx: &mut App) {
        let Some(path) = crate::ledger::global().map(|ledger| ledger.path().to_owned()) else {
            return;
        };
        cx.set_global(Self::default());
        cx.spawn(async move |cx| {
            loop {
                let wanted = cx.update(|cx| wanted(&active::all(cx)));
                let reading = path.clone();
                let sums = cx
                    .background_executor()
                    .spawn(async move { sum(&reading, wanted) })
                    .await;
                cx.update(|cx| {
                    let changed = cx.global::<Self>().by_slug != sums;
                    cx.global_mut::<Self>().by_slug = sums;
                    if changed {
                        cx.refresh_windows();
                    }
                });
                cx.background_executor().timer(REFRESH).await;
            }
        })
        .detach();
    }

    /// Sets a company's spend, as a test does without a ledger.
    #[cfg(test)]
    pub(crate) fn fixture(spend: impl IntoIterator<Item = (String, f64)>) -> Self {
        Self {
            by_slug: spend.into_iter().collect(),
        }
    }
}

/// The companies whose spend is summed: those with any budget set.
fn wanted(companies: &[std::sync::Arc<Company>]) -> Vec<(String, BudgetPeriod)> {
    companies
        .iter()
        .filter(|company| {
            let budgets = &company.budgets;
            budgets.soft_usd.is_some() || budgets.hard_usd.is_some()
        })
        .map(|company| (company.slug.clone(), company.budgets.period))
        .collect()
}

/// Sums each wanted company's spend. Blocks; a company whose sum cannot be
/// read is left out, so its spend reads as unknown.
fn sum(path: &Path, wanted: Vec<(String, BudgetPeriod)>) -> HashMap<String, f64> {
    wanted
        .into_iter()
        .filter_map(|(slug, period)| {
            let since = current_period_start(period);
            match crate::ledger::read_company_cost(path, &slug, since) {
                Ok(totals) => Some((slug, totals.cost_micro_usd as f64 / 1e6)),
                Err(error) => {
                    tracing::debug!(%error, slug, "Cannot sum a company's spend");
                    None
                }
            }
        })
        .collect()
}

/// The company's spend in its budget's current period, once summed; `None`
/// while unknown, so no warning shows.
pub(crate) fn spend(company: &Company, cx: &App) -> Option<f64> {
    cx.try_global::<Spend>()?
        .by_slug
        .get(&company.slug)
        .copied()
}
