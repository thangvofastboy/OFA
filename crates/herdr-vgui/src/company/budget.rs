//! Where a company's spend stands against its budgets. Phase 4 only warns
//! past the soft budget; enforcing the hard budget is the `policy` phase's.
use super::model::{Budgets, Company};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BudgetState {
    /// No spend is known, or no budget is set.
    Unknown,
    Within,
    /// At or past the soft budget: the switcher shows an amber chip.
    OverSoft,
    /// At or past the hard budget.
    OverHard,
}

/// Where `spend`, in US dollars for the budget's current period, stands.
pub(crate) fn state(budgets: &Budgets, spend: Option<f64>) -> BudgetState {
    let Some(spend) = spend.filter(|spend| spend.is_finite()) else {
        return BudgetState::Unknown;
    };
    if budgets.hard_usd.is_some_and(|hard| spend >= hard) {
        BudgetState::OverHard
    } else if budgets.soft_usd.is_some_and(|soft| spend >= soft) {
        BudgetState::OverSoft
    } else if budgets.soft_usd.is_some() || budgets.hard_usd.is_some() {
        BudgetState::Within
    } else {
        BudgetState::Unknown
    }
}

impl BudgetState {
    /// Whether the soft-budget warning shows.
    pub(crate) fn warns(self) -> bool {
        matches!(self, Self::OverSoft | Self::OverHard)
    }
}

/// The company's spend in its budget's current period, once per-run cost
/// tracking can attribute runs to companies. Until then nothing is known,
/// so no warning shows.
pub(crate) fn spend(_company: &Company) -> Option<f64> {
    None
}
