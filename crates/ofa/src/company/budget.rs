//! Where a company's spend stands against its budgets, and when a budget's
//! period began. `policy::authorize` enforces the hard budget.
use super::model::{BudgetPeriod, Budgets};
use chrono::{DateTime, Datelike, Days, Local, NaiveTime, TimeZone, Utc};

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
    /// The word `budget --json` names it by.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Within => "within",
            Self::OverSoft => "over_soft",
            Self::OverHard => "over_hard",
        }
    }

    /// Whether the soft-budget warning shows.
    pub(crate) fn warns(self) -> bool {
        matches!(self, Self::OverSoft | Self::OverHard)
    }
}

/// When the budget period holding `now` began: local midnight today, on
/// this week's Monday, or on the first of this month.
pub(crate) fn period_start<Tz: TimeZone>(
    period: BudgetPeriod,
    now: &DateTime<Tz>,
) -> DateTime<Utc> {
    let today = now.date_naive();
    let day = match period {
        BudgetPeriod::Day => today,
        BudgetPeriod::Week => today
            .checked_sub_days(Days::new(u64::from(today.weekday().num_days_from_monday())))
            .unwrap_or(today),
        BudgetPeriod::Month => today.with_day(1).unwrap_or(today),
    };
    let midnight = day.and_time(NaiveTime::MIN);
    // A midnight a clock change skips starts at the first instant after it.
    now.timezone()
        .from_local_datetime(&midnight)
        .earliest()
        .map_or_else(|| midnight.and_utc(), |at| at.with_timezone(&Utc))
}

/// [`period_start`] in the machine's time zone, now.
pub(crate) fn current_period_start(period: BudgetPeriod) -> DateTime<Utc> {
    period_start(period, &Local::now())
}

/// When the oldest budget period still open at `now` began, over every
/// period a company or a member's spend cap may use. Spend from before it
/// counts toward no open period.
pub(crate) fn oldest_open_period_start<Tz: TimeZone>(now: &DateTime<Tz>) -> DateTime<Utc> {
    BudgetPeriod::ALL
        .into_iter()
        .map(|period| period_start(period, now))
        .min()
        .unwrap_or_else(|| now.with_timezone(&Utc))
}

/// [`oldest_open_period_start`] in the machine's time zone, now.
pub(crate) fn current_oldest_open_period_start() -> DateTime<Utc> {
    oldest_open_period_start(&Local::now())
}
