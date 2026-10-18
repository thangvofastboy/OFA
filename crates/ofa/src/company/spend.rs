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
use uuid::Uuid;

/// The most runs per company whose spend is kept for the per-run limit;
/// the most expensive come first, so the ones that matter are the ones kept.
const MAX_RUNS: usize = 2000;

/// How often spend is summed again; the cost scanner records about as often.
const REFRESH: Duration = Duration::from_secs(30);

/// Each company's spend by slug, in US dollars for its current period.
#[derive(Debug, Default)]
pub(crate) struct Spend {
    by_slug: HashMap<String, f64>,
    /// What each run of a company with a per-run limit spent in all.
    by_run: HashMap<(Uuid, String), f64>,
    /// What each member of a company whose roles set a spend cap spent in
    /// the company's budget period, by company slug and member.
    by_member: HashMap<(String, String), f64>,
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
                let (wanted, limited, capped) = cx.update(|cx| {
                    let all = active::all(cx);
                    (wanted(&all), limited(&all), capped(&all))
                });
                let reading = path.clone();
                let (sums, runs, members) = cx
                    .background_executor()
                    .spawn(async move {
                        (
                            sum(&reading, wanted),
                            sum_runs(&reading, limited),
                            sum_members(&reading, capped),
                        )
                    })
                    .await;
                cx.update(|cx| {
                    let spend = cx.global_mut::<Self>();
                    let changed =
                        spend.by_slug != sums || spend.by_run != runs || spend.by_member != members;
                    spend.by_slug = sums;
                    spend.by_run = runs;
                    spend.by_member = members;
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
            by_run: HashMap::new(),
            by_member: HashMap::new(),
        }
    }

    /// Sets what a run spent, as a test does without a ledger.
    #[cfg(test)]
    pub(crate) fn with_run(mut self, repo: Uuid, run: &str, spent: f64) -> Self {
        self.by_run.insert((repo, run.to_owned()), spent);
        self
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

/// The companies with a per-run limit, whose runs' spend is summed.
fn limited(companies: &[std::sync::Arc<Company>]) -> Vec<String> {
    companies
        .iter()
        .filter(|company| company.budgets.per_run_hard_usd.is_some())
        .map(|company| company.slug.clone())
        .collect()
}

/// The companies with a role that caps spend, with their budget period.
fn capped(companies: &[std::sync::Arc<Company>]) -> Vec<(String, BudgetPeriod)> {
    companies
        .iter()
        .filter(|company| {
            company
                .roles
                .iter()
                .any(|role| role.permissions.spend_cap_usd.is_some())
        })
        .map(|company| (company.slug.clone(), company.budgets.period))
        .collect()
}

/// Sums what each member of the `wanted` companies spent in the period.
/// Blocks; a company that cannot be read has no member listed, so they
/// read as unknown.
fn sum_members(path: &Path, wanted: Vec<(String, BudgetPeriod)>) -> HashMap<(String, String), f64> {
    let mut members = HashMap::new();
    for (slug, period) in wanted {
        let since = current_period_start(period);
        match crate::ledger::read_company_member_costs(path, &slug, since) {
            Ok(rows) => members.extend(
                rows.into_iter()
                    .map(|(member, micro)| ((slug.clone(), member), micro as f64 / 1e6)),
            ),
            Err(error) => tracing::debug!(%error, slug, "Cannot sum a company's members"),
        }
    }
    members
}

/// Sums what each run of the `slugs` companies spent. Blocks; a company
/// whose runs cannot be read has none listed, so they read as unknown.
fn sum_runs(path: &Path, slugs: Vec<String>) -> HashMap<(Uuid, String), f64> {
    let mut runs = HashMap::new();
    for slug in slugs {
        match crate::ledger::read_company_run_costs(path, &slug, MAX_RUNS) {
            Ok(rows) => runs.extend(
                rows.into_iter()
                    .map(|(repo, run, micro)| ((repo, run), micro as f64 / 1e6)),
            ),
            Err(error) => tracing::debug!(%error, slug, "Cannot sum a company's runs"),
        }
    }
    runs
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

/// What run `run` of repository `repo` spent in all, once summed; `None`
/// while unknown, or when its company sets no per-run limit.
pub(crate) fn run_spend(repo: Uuid, run: &str, cx: &App) -> Option<f64> {
    cx.try_global::<Spend>()?
        .by_run
        .get(&(repo, run.to_owned()))
        .copied()
}

/// What `member` of `company` spent in its budget period, once summed;
/// `None` while unknown, or when no role of the company caps spend.
pub(crate) fn member_spend(company: &Company, member: &str, cx: &App) -> Option<f64> {
    cx.try_global::<Spend>()?
        .by_member
        .get(&(company.slug.clone(), member.to_owned()))
        .copied()
}

/// The members of `company` who spent their role's cap or more.
pub(crate) fn capped_members(company: &Company, cx: &App) -> std::collections::HashSet<String> {
    company
        .agents
        .iter()
        .filter(|member| {
            company
                .role(&member.role)
                .and_then(|role| role.permissions.spend_cap_usd)
                .zip(member_spend(company, &member.id, cx))
                .is_some_and(|(cap, spent)| spent >= cap)
        })
        .map(|member| member.id.clone())
        .collect()
}
