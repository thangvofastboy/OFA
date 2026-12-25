//! Where the panes a phone's grid asks about are read, settled on the UI
//! thread from the frontmost window's endpoints. It reads no socket or file,
//! so it never blocks; the reads run on the HTTP thread.
use super::super::{
    api::Failure,
    desk::{Repeated, endpoint_for},
    peek::{Entry, Resolved, Target, Unavailable, Via},
    screen::with_frontmost,
};
use crate::{agent_peek, window::HerdrWindow};
use gpui::App;
use herdr_client::{ConnectTarget, protocol::ClientShellSnapshot};

/// One answer per entry; `Unavailable` without a window to ask.
pub(in crate::remote) fn resolve(cx: &App, entries: &[Entry]) -> Result<Vec<Resolved>, Failure> {
    with_frontmost(cx, |view| {
        entries
            .iter()
            .map(|entry| resolve_one(view, entry))
            .collect()
    })
    .ok_or(Failure::Unavailable)
}

/// Only an agent a host lists is read; an id on two hosts needs `host_id`.
///
/// The boot id is the one the window holds now. Should the daemon restart
/// before the HTTP thread reads, the read reaches the new boot, where the id
/// may name another pane, perhaps not an agent's, whose rows that one reply
/// then shows. The preview is kept under the old boot's key, which the next
/// resolve no longer asks for, and is dropped once the new boot's first read
/// is cached.
pub(in crate::remote) fn resolve_one(view: &HerdrWindow, entry: &Entry) -> Resolved {
    let listed = |snapshot: &ClientShellSnapshot| {
        snapshot
            .agents
            .iter()
            .any(|agent| agent.pane_id == entry.pane_id)
    };
    let host_id = entry.host_id.as_deref();
    let Ok(index) = endpoint_for(view, host_id, Repeated::Refuse, listed) else {
        // Its refusal says why only in words, so the hosts are counted.
        let holders = match host_id {
            Some(_) => 0,
            None => snapshots(view).filter(|snapshot| listed(snapshot)).count(),
        };
        return Err(refusal(holders));
    };
    let endpoint = &view.endpoints[index];
    let live = if index == view.selected_endpoint {
        &view.live
    } else {
        &endpoint.live
    };
    let snapshot = live.snapshot.as_deref().ok_or(Unavailable::Gone)?;
    Ok(Target {
        boot_id: snapshot.boot_id.clone(),
        endpoint_id: endpoint.id.clone(),
        via: via(&endpoint.connection.target)?,
    })
}

/// Each enabled endpoint's snapshot, the selected one's from the window's
/// live state, as `endpoint_for` reads them.
fn snapshots(view: &HerdrWindow) -> impl Iterator<Item = &ClientShellSnapshot> {
    view.endpoints
        .iter()
        .enumerate()
        .filter(|(_, endpoint)| endpoint.enabled)
        .filter_map(|(index, endpoint)| match index == view.selected_endpoint {
            true => view.live.snapshot.as_deref(),
            false => endpoint.live.snapshot.as_deref(),
        })
}

/// Why a pane `holders` hosts list was not resolved.
pub(in crate::remote) fn refusal(holders: usize) -> Unavailable {
    if holders > 1 {
        Unavailable::Ambiguous
    } else {
        Unavailable::Gone
    }
}

/// How an endpoint's daemon is read: its API socket on this computer, beside
/// the standard client socket only.
pub(in crate::remote) fn via(target: &ConnectTarget) -> Result<Via, Unavailable> {
    if target.is_remote() {
        return Ok(Via::Remote);
    }
    let client = target.socket_path().map_err(|_| Unavailable::NoSocket)?;
    agent_peek::api_socket(&client)
        .map(Via::LocalSocket)
        .map_err(|_| Unavailable::NoSocket)
}
