//! `autopilot`: `status` and `queue` are answered here from the company
//! files and the ledger, whether or not herdr-vgui runs; `stop` asks the
//! running app for its emergency stop. Approving a proposal is only ever
//! done in the app's Autopilot window.
use super::{Output, company::Places};
use crate::{
    autopilot::{AutopilotMode, Proposal},
    cli::control::AutopilotCommand,
    company::Company,
    control::{
        client::Context,
        protocol::{Request, work::WorkOp},
    },
    ledger::{self, MAX_PENDING, MAX_ROWS, ProposalStatus, Query, Store, StoredProposal, Subject},
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::path::Path;

pub(in crate::control::client) fn autopilot(
    command: AutopilotCommand,
    context: &Context,
) -> crate::Result<Output> {
    match command {
        AutopilotCommand::Status => {
            status_at(&Places::find()?.company(None)?, ledger::path().as_deref())
        }
        AutopilotCommand::Queue => {
            queue_at(&Places::find()?.company(None)?, ledger::path().as_deref())
        }
        AutopilotCommand::Stop => context.act(Request::Work, WorkOp::AutopilotStop),
    }
}

#[derive(Serialize)]
struct Status<'a> {
    company: &'a str,
    name: &'a str,
    mode: AutopilotMode,
    paused_reason: Option<String>,
    waiting: usize,
    last_plan: Option<Plan>,
}

#[derive(Serialize)]
struct Plan {
    at: DateTime<Utc>,
    summary: String,
}

/// `company`'s autopilot as the ledger at `ledger` records it.
pub(super) fn status_at(company: &Company, ledger: Option<&Path>) -> crate::Result<Output> {
    let store = ledger.map(Store::open_read).transpose()?.flatten();
    let row = match &store {
        Some(store) if !company.implicit => store.autopilot_mode(&company.slug)?,
        _ => None,
    };
    let waiting = match &store {
        Some(store) => store
            .proposals(&company.slug, &[ProposalStatus::Pending], MAX_PENDING)?
            .len(),
        None => 0,
    };
    let last_plan = match &store {
        Some(store) => last_plan(store, &company.slug)?,
        None => None,
    };
    let mode = row
        .as_ref()
        .map_or(AutopilotMode::Off, |row| AutopilotMode::parse(&row.mode));
    let status = Status {
        company: &company.slug,
        name: company.display_name(),
        mode,
        paused_reason: row.and_then(|row| row.paused_reason),
        waiting,
        last_plan,
    };
    let mut text = format!(
        "{} ({}): autopilot {}; {} proposal(s) waiting for approval",
        status.name,
        status.company,
        mode.key(),
        waiting
    );
    if company.implicit {
        text.push_str("\nThe default company has no autopilot; choose or create a company.");
    }
    if let Some(reason) = &status.paused_reason {
        text.push_str(&format!("\nLast stopped: {reason}"));
    }
    if let Some(plan) = &status.last_plan {
        text.push_str(&format!(
            "\nLast plan {}: {}",
            plan.at
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M"),
            plan.summary
        ));
    }
    Output::data(text, &status)
}

/// The newest planning summary in `slug`'s autopilot timeline.
fn last_plan(store: &Store, slug: &str) -> crate::Result<Option<Plan>> {
    let Subject::Run { repo, run } = crate::autopilot::subject(slug) else {
        return Ok(None);
    };
    let query = Query {
        repo: Some(repo),
        run,
        after: None,
        limit: MAX_ROWS,
    };
    Ok(store
        .timeline(&query)?
        .into_iter()
        .rev()
        .find(|entry| entry.kind == ledger::TimelineKind::AutopilotPlan)
        .and_then(|entry| {
            Some(Plan {
                at: entry.at,
                summary: entry.payload.get("reason")?.as_str()?.to_owned(),
            })
        }))
}

/// `company`'s waiting proposals, newest first.
pub(super) fn queue_at(company: &Company, ledger: Option<&Path>) -> crate::Result<Output> {
    let rows: Vec<StoredProposal> = match ledger.map(Store::open_read).transpose()?.flatten() {
        Some(store) => store.proposals(&company.slug, &[ProposalStatus::Pending], MAX_PENDING)?,
        None => Vec::new(),
    };
    let text = rows.iter().map(line).collect::<Vec<_>>().join("\n");
    let json = serde_json::json!({ "company": company.slug, "proposals": rows });
    if rows.is_empty() {
        return Ok(Output::data(
            format!(
                "No proposal of {} waits for approval",
                company.display_name()
            ),
            &json,
        )?
        .nothing());
    }
    Output::data(text, &json)
}

fn line(stored: &StoredProposal) -> String {
    let Ok(proposal) = serde_json::from_value::<Proposal>(stored.proposal.clone()) else {
        return format!("{:>5}  (unreadable proposal {})", stored.id, stored.key);
    };
    let mut head = format!("{:>5}  {}", stored.id, proposal.label());
    if let Some(issue) = &proposal.issue {
        head.push_str(&format!(" · {issue}"));
    }
    let mut details: Vec<String> = Vec::new();
    if let Some(member) = proposal.member() {
        details.push(format!("member {member}"));
    }
    if let Some(persona) = proposal.persona() {
        details.push(format!("persona {persona}"));
    }
    if let Some(repo) = proposal.repo() {
        details.push(format!("repo {repo}"));
    }
    let mut text = format!(
        "{head}\n       {}",
        crate::control::client::printable(&proposal.reason, 400)
    );
    if !details.is_empty() {
        text.push_str(&format!("\n       {}", details.join(", ")));
    }
    text
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
