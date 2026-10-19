//! What the phone's remote control reads from the autopilot and asks of it,
//! as JSON the web app draws. Every call runs on the UI thread, from the
//! autopilot global as last read; deciding goes through the same `decide` the
//! queue window uses, so a phone's approval acts as the user, through the
//! company's permissions, like a click there.
use super::{Autopilot, decide, mode, sync::window_facts};
use crate::{company, i18n::tr, ledger::ProposalStatus};
use gpui::App;
use herdr_client::protocol::AgentStatus;
use serde_json::{Value, json};
use std::collections::HashSet;

/// The most characters of any text sent to the phone.
const MAX_TEXT: usize = 300;
/// The most characters of the latest digest sent to the phone.
const DIGEST_CHARS: usize = 1000;
/// The most proposals and workspaces listed.
const MAX_ITEMS: usize = 100;

fn short(text: &str) -> String {
    text.chars().take(MAX_TEXT).collect()
}

/// The active company, the autopilot's mode, and how much waits.
pub(crate) fn overview(cx: &App) -> Value {
    let company = company::active(cx);
    let summary = cx
        .try_global::<Autopilot>()
        .and_then(|autopilot| autopilot.summary(&company.slug))
        .map(short);
    json!({
        "company": short(company.display_name()),
        "digest": crate::routines::Scheduler::latest_digest(cx).map(|text| text.chars().take(DIGEST_CHARS).collect::<String>()),
        "mode": mode(&company, cx).key(),
        "waiting": super::waiting(cx),
        "summary": summary,
    })
}

/// The proposals waiting for the active company, as the queue window lists them.
pub(crate) fn queue(cx: &App) -> Value {
    let slug = company::active(cx).slug.clone();
    let items: Vec<Value> = cx
        .try_global::<Autopilot>()
        .filter(|autopilot| autopilot.queue().company == slug)
        .map(|autopilot| {
            autopilot
                .queue()
                .waiting()
                .filter_map(|row| {
                    let proposal = row.proposal.as_ref()?;
                    Some(json!({
                        "id": row.stored.id,
                        "label": tr(proposal.label()),
                        "reason": short(&proposal.reason),
                        "issue": proposal.issue.as_deref().map(short),
                        "repo": proposal.repo().map(short),
                        "member": proposal.member().map(short),
                        "persona": proposal.persona().map(short),
                    }))
                })
                .take(MAX_ITEMS)
                .collect()
        })
        .unwrap_or_default();
    json!({ "items": items })
}

/// The workspaces of this machine's daemons with what their agents are doing.
pub(crate) fn agents(cx: &App) -> Value {
    let workspaces: Vec<Value> = window_facts(cx)
        .workspaces
        .iter()
        .take(MAX_ITEMS)
        .map(|workspace| {
            let status = match workspace.agent_status {
                AgentStatus::Idle => "idle",
                AgentStatus::Working => "working",
                AgentStatus::Blocked => "blocked",
                AgentStatus::Done => "done",
                AgentStatus::Unknown => "unknown",
            };
            json!({
                "label": short(&workspace.label),
                "branch": workspace.branch.as_deref().map(short),
                "status": status,
            })
        })
        .collect();
    json!({ "workspaces": workspaces })
}

/// Approves or rejects those of `ids` the active company still has waiting,
/// carrying them out as the queue window does. The reason, when none can be.
pub(crate) fn decide_waiting(ids: &[i64], approve: bool, cx: &mut App) -> Result<Value, String> {
    let slug = company::active(cx).slug.clone();
    let waiting: HashSet<i64> = cx
        .try_global::<Autopilot>()
        .filter(|autopilot| autopilot.queue().company == slug)
        .map(|autopilot| {
            autopilot
                .queue()
                .waiting()
                .filter(|row| row.stored.status == ProposalStatus::Pending)
                .map(|row| row.stored.id)
                .collect()
        })
        .unwrap_or_default();
    let accepted: Vec<i64> = ids
        .iter()
        .copied()
        .filter(|id| waiting.contains(id))
        .collect();
    if accepted.is_empty() {
        return Err(tr("None of those proposals is waiting any more").to_owned());
    }
    let count = accepted.len();
    if approve {
        decide::approve(accepted, cx);
    } else {
        decide::reject(accepted, cx);
    }
    Ok(json!({ "requested": ids.len(), "accepted": count, "approve": approve }))
}

/// The emergency stop, with what it reports.
pub(crate) fn stop(cx: &mut App) -> Result<Value, String> {
    let stopped = super::emergency_stop(cx).map_err(|error| error.to_string())?;
    let message = if stopped.companies.is_empty() {
        format!(
            "No autopilot was proposing; {} waiting proposals cleared",
            stopped.cleared
        )
    } else {
        format!(
            "Autopilot stopped for {}; {} waiting proposals cleared",
            stopped.companies.join(", "),
            stopped.cleared
        )
    };
    Ok(json!({ "message": message }))
}
