//! What the phone's remote control reads from the autopilot and asks of it,
//! as JSON the web app draws. Every call runs on the UI thread, from the
//! autopilot global as last read; deciding goes through the same `decide` the
//! queue window uses, so a phone's approval acts as the user, through the
//! company's permissions, like a click there.
use super::{Autopilot, decide, mode, sync::windows};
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

/// One tab as the phone lists it, carrying focused/first pane path, label, count, and zoom state.
pub(super) fn tab_json(
    tab: &herdr_client::protocol::ClientShellTab,
    panes: &[herdr_client::protocol::ClientShellPane],
    focused: bool,
    host_id: &str,
    host_label: &str,
) -> Value {
    let mut pane_count = 0usize;
    let mut primary_pane = None;
    for pane in panes {
        if pane.tab_id == tab.tab_id {
            pane_count += 1;
            if primary_pane.is_none() || pane.focused {
                primary_pane = Some(pane);
            }
        }
    }
    let cwd = primary_pane
        .and_then(|pane| pane.foreground_cwd.as_deref().or(pane.cwd.as_deref()))
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(short);
    let pane_label = primary_pane
        .and_then(|pane| pane.label.as_deref())
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .map(short);
    json!({
        "id": short(&tab.tab_id),
        "workspace_id": short(&tab.workspace_id),
        "host_id": short(host_id),
        "host_label": short(host_label),
        "number": tab.number,
        "label": short(&tab.label),
        "status": status_key(tab.agent_status),
        "focused": focused,
        "zoomed": tab.zoomed,
        "pane_count": pane_count,
        "cwd": cwd,
        "pane_label": pane_label,
    })
}

/// One agent as the phone lists it; `favorite` when it is starred.
pub(super) fn agent_json(
    agent: &herdr_client::protocol::ClientShellAgent,
    favorite: bool,
    focused: bool,
    host_id: &str,
    host_label: &str,
) -> Value {
    let label = [
        &agent.name,
        &agent.display_agent,
        &agent.agent,
        &agent.terminal_title_stripped,
    ]
    .into_iter()
    .flatten()
    .find(|text| !text.trim().is_empty())
    .map_or_else(|| tr("Agent").to_owned(), |text| short(text));
    json!({
        "pane_id": short(&agent.pane_id),
        "workspace_id": short(&agent.workspace_id),
        // The phone names the agent's chip after its tab.
        "tab_id": short(&agent.tab_id),
        "host_id": short(host_id),
        "host_label": short(host_label),
        "label": label,
        // Which agent runs, so the phone asks Claude Code's for sub-agents.
        "kind": agent.agent.as_deref().map(short),
        "title": agent.terminal_title_stripped.as_deref().map(short),
        "status": status_key(agent.agent_status),
        "focused": focused,
        // Rises with each state change, so the phone can tell the
        // question it answers from a later one in the same pane.
        "state_seq": agent.state_change_seq,
        "favorite": favorite,
    })
}

/// The workspaces of every enabled host in the frontmost window with what their
/// agents are doing, so the phone can list and directly control agents across
/// devices.
pub(crate) fn agents(cx: &App) -> Value {
    let Some(view) = windows(cx)
        .into_iter()
        .find_map(|handle| handle.read(cx).ok())
    else {
        return json!({ "workspaces": [], "tabs": [], "agents": [] });
    };
    let starred = crate::agent_favorites::AgentFavorites::current(cx);
    let mut hosts = Vec::new();
    let mut workspaces = Vec::new();
    let mut tabs = Vec::new();
    let mut agents = Vec::new();
    let selected_host_id = view
        .endpoints
        .get(view.selected_endpoint)
        .map(|endpoint| short(&endpoint.id));
    for (index, endpoint) in view.endpoints.iter().enumerate() {
        if !endpoint.enabled {
            continue;
        }
        let selected = index == view.selected_endpoint;
        hosts.push(json!({
            "id": short(&endpoint.id),
            "label": short(&endpoint.label),
            "remote": endpoint.connection.target.is_remote(),
            "selected": selected,
        }));
        let live = if selected { &view.live } else { &endpoint.live };
        let Some(snapshot) = live.snapshot.as_deref() else {
            continue;
        };
        let host_key = crate::agent_favorites::host_key(endpoint);
        for workspace in &snapshot.workspaces {
            if workspaces.len() >= MAX_ITEMS {
                break;
            }
            workspaces.push(json!({
                "id": short(&workspace.workspace_id),
                "host_id": short(&endpoint.id),
                "host_label": short(&endpoint.label),
                "label": short(&workspace.label),
                "branch": workspace.branch.as_deref().map(short),
                "status": status_key(workspace.agent_status),
                "focused": selected && workspace.focused,
            }));
        }
        for tab in &snapshot.tabs {
            if tabs.len() >= MAX_ITEMS {
                break;
            }
            tabs.push(tab_json(
                tab,
                &snapshot.panes,
                selected && tab.focused,
                &endpoint.id,
                &endpoint.label,
            ));
        }
        for agent in &snapshot.agents {
            if agents.len() >= MAX_ITEMS {
                break;
            }
            agents.push(agent_json(
                agent,
                starred.contains(&host_key, &agent.pane_id),
                selected && agent.focused,
                &endpoint.id,
                &endpoint.label,
            ));
        }
    }
    json!({
        "workspaces": workspaces,
        "tabs": tabs,
        "agents": agents,
        "hosts": hosts,
        "selected_host_id": selected_host_id,
    })
}

/// Stars or unstars the agent the phone names in `pane` on `host_id` (or the
/// first matching enabled endpoint when `host_id` is omitted).
pub(crate) fn favorite_on(cx: &mut App, pane: &str, host_id: Option<&str>, favorite: bool) -> bool {
    windows(cx)
        .into_iter()
        .find_map(|handle| {
            handle
                .update(cx, |view, _, cx| {
                    view.star_phone_agent(pane, host_id, favorite, cx)
                })
                .ok()
        })
        .unwrap_or(false)
}

fn status_key(status: AgentStatus) -> &'static str {
    match status {
        AgentStatus::Idle => "idle",
        AgentStatus::Working => "working",
        AgentStatus::Blocked => "blocked",
        AgentStatus::Done => "done",
        AgentStatus::Unknown => "unknown",
    }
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
