//! What happened for one company since a day, read from OFA's ledger: its
//! spend by member, its runs' timeline entries counted by kind, and the
//! proposals waiting for the user. `ofa digest` prints it, and a routine
//! whose action is `digest` shows it when it comes due.
use crate::ledger;
use chrono::{DateTime, Local, NaiveDate, NaiveTime, Utc};
use serde_json::{Value, json};
use std::{fmt::Write as _, path::Path};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Digest {
    pub(crate) slug: String,
    pub(crate) name: String,
    pub(crate) day: NaiveDate,
    pub(crate) spend_usd: f64,
    /// Each member and what their runs spent, most first.
    pub(crate) members: Vec<(String, f64)>,
    /// Each timeline kind and how many entries it has.
    pub(crate) activity: Vec<(String, i64)>,
    pub(crate) waiting: usize,
}

impl Digest {
    /// `slug`'s digest from the local midnight of `day`. Blocks.
    pub(crate) fn read(
        path: &Path,
        slug: &str,
        name: &str,
        day: NaiveDate,
    ) -> ledger::Result<Self> {
        let from = local_midnight(day);
        let (activity, waiting) = ledger::read_digest(path, slug, from)?;
        let usd = |micro: i64| micro as f64 / 1e6;
        let mut members: Vec<(String, f64)> = ledger::read_company_member_costs(path, slug, from)?
            .into_iter()
            .map(|(member, micro)| (member, usd(micro)))
            .collect();
        members.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let total = ledger::read_company_cost(path, slug, from)?;
        Ok(Self {
            slug: slug.to_owned(),
            name: name.to_owned(),
            day,
            spend_usd: usd(total.cost_micro_usd),
            members,
            activity,
            waiting,
        })
    }

    pub(crate) fn text(&self) -> String {
        let mut text = format!("{} ({}) since {}", self.name, self.slug, self.day);
        let _ = write!(
            text,
            "\nEstimated spend: ${:.2} (list prices)",
            self.spend_usd
        );
        for (member, usd) in &self.members {
            let _ = write!(text, "\n  {member:<20}${usd:.2}");
        }
        if self.activity.is_empty() {
            text.push_str("\nNo run activity recorded");
        } else {
            let line: Vec<_> = self
                .activity
                .iter()
                .map(|(kind, count)| format!("{kind} {count}"))
                .collect();
            let _ = write!(text, "\nActivity: {}", line.join(", "));
        }
        let _ = write!(text, "\nWaiting for you: {} proposal(s)", self.waiting);
        text
    }

    pub(crate) fn json(&self) -> Value {
        json!({
            "company": self.slug,
            "since": self.day,
            "estimate": true,
            "spend_usd": self.spend_usd,
            "members": self
                .members
                .iter()
                .map(|(member, usd)| json!({ "member": member, "spend_usd": usd }))
                .collect::<Vec<_>>(),
            "activity": self
                .activity
                .iter()
                .map(|(kind, count)| json!({ "kind": kind, "count": count }))
                .collect::<Vec<_>>(),
            "waiting": self.waiting,
        })
    }
}

pub(crate) fn local_midnight(day: NaiveDate) -> DateTime<Utc> {
    day.and_time(NaiveTime::MIN)
        .and_local_timezone(Local)
        .earliest()
        .map_or_else(|| day.and_time(NaiveTime::MIN).and_utc(), |at| at.to_utc())
}
