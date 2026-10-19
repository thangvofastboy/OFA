//! `digest`, answered by this process from OFA's ledger: what one company's
//! runs spent and did since a day, and what waits for the user.
use super::{Output, company::Places};
use crate::ledger;
use chrono::{DateTime, Local, NaiveDate, NaiveTime, Utc};
use serde_json::json;
use std::fmt::Write as _;

pub(in crate::control::client) fn digest(
    slug: Option<&str>,
    since: Option<NaiveDate>,
) -> crate::Result<Output> {
    let path = ledger::path().ok_or(crate::Error::MissingStateRoot)?;
    let company = Places::find()?.company(slug)?;
    let day = since.unwrap_or_else(|| Local::now().date_naive());
    read(&path, &company.slug, company.display_name(), day)
}

pub(super) fn read(
    path: &std::path::Path,
    slug: &str,
    name: &str,
    day: NaiveDate,
) -> crate::Result<Output> {
    let from = local_midnight(day);
    let (counts, waiting) = ledger::read_digest(path, slug, from)?;
    let mut members = ledger::read_company_member_costs(path, slug, from)?;
    members.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let total = ledger::read_company_cost(path, slug, from)?;
    let usd = |micro: i64| micro as f64 / 1e6;

    let mut text = format!("{name} ({slug}) since {day}");
    let _ = write!(
        text,
        "\nEstimated spend: ${:.2} (list prices)",
        usd(total.cost_micro_usd)
    );
    for (member, micro) in &members {
        let _ = write!(text, "\n  {member:<20}${:.2}", usd(*micro));
    }
    if counts.is_empty() {
        text.push_str("\nNo run activity recorded");
    } else {
        let line: Vec<_> = counts
            .iter()
            .map(|(kind, count)| format!("{kind} {count}"))
            .collect();
        let _ = write!(text, "\nActivity: {}", line.join(", "));
    }
    let _ = write!(text, "\nWaiting for you: {waiting} proposal(s)");

    let data = json!({
        "company": slug,
        "since": day,
        "estimate": true,
        "spend_usd": usd(total.cost_micro_usd),
        "members": members
            .iter()
            .map(|(member, micro)| json!({ "member": member, "spend_usd": usd(*micro) }))
            .collect::<Vec<_>>(),
        "activity": counts
            .iter()
            .map(|(kind, count)| json!({ "kind": kind, "count": count }))
            .collect::<Vec<_>>(),
        "waiting": waiting,
    });
    Output::data(text, &data)
}

fn local_midnight(day: NaiveDate) -> DateTime<Utc> {
    day.and_time(NaiveTime::MIN)
        .and_local_timezone(Local)
        .earliest()
        .map_or_else(|| day.and_time(NaiveTime::MIN).and_utc(), |at| at.to_utc())
}

#[cfg(test)]
mod tests;
