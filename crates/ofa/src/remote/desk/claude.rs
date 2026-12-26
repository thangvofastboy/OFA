//! The window's half of a Claude command from the phone or the palette: each
//! step finds its pane and checks it with [`claude_target`] again, as the
//! caller waits between the words and Enter. UI thread only.
use super::{Repeated, endpoint_for, not_connected, not_here, with_window};
use crate::{
    claude_commands::{Danger, claude_target},
    remote::{
        api::{ClaudeAnswer, ClaudeCall, ClaudeFailure, ClaudePane, Failure, Typed},
        terminal::{self, Input},
    },
};
use gpui::App;
use herdr_client::protocol::{ClientKeyCode, ClientShellSnapshot};

pub(crate) fn claude(cx: &mut App, call: ClaudeCall) -> Result<ClaudeAnswer, ClaudeFailure> {
    with_window(cx, |view, _, _| Ok(step(view, call))).unwrap_or_else(|failure| Err(failure.into()))
}

pub(crate) fn step(
    view: &crate::window::HerdrWindow,
    call: ClaudeCall,
) -> Result<ClaudeAnswer, ClaudeFailure> {
    match call {
        ClaudeCall::Pane {
            danger,
            host,
            idle_only,
            pane,
        } => {
            // A command to confirm names its host; a repeated pane id is
            // never settled by which host happens to be selected.
            let repeated = if danger == Danger::None {
                Repeated::PreferSelected
            } else {
                Repeated::Refuse
            };
            let index = find(view, host.as_deref(), repeated, &pane)?;
            let snapshot = snapshot(view, index)?;
            claude_target(snapshot, &pane, idle_only)?;
            let tab_id = tab_of(snapshot, &pane).ok_or_else(not_here)?.to_owned();
            let tab = snapshot
                .tabs
                .iter()
                .find(|tab| tab.tab_id == tab_id)
                .map(|tab| tab.label.clone())
                .unwrap_or_default();
            let endpoint = &view.endpoints[index];
            Ok(ClaudeAnswer::Pane(ClaudePane {
                boot_id: snapshot.boot_id.clone(),
                host: endpoint.label.clone(),
                host_id: endpoint.id.clone(),
                tab,
                tab_id,
            }))
        }
        ClaudeCall::Words {
            boot_id,
            host,
            idle_only,
            pane,
            tab_id,
            text,
        } => {
            let index = find(view, Some(&host), Repeated::Refuse, &pane)?;
            if index == view.selected_endpoint && !view.input_ready() {
                return Err(not_connected().into());
            }
            let snapshot = snapshot(view, index)?;
            // Herdr reuses pane ids after a restart: the preview's pane is
            // only this one on the same boot and in the same tab.
            if snapshot.boot_id != boot_id || tab_of(snapshot, &pane) != Some(tab_id.as_str()) {
                return Err(ClaudeFailure::Stale);
            }
            claude_target(snapshot, &pane, idle_only)?;
            send(view, index, snapshot, &pane, Input::Text(text))?;
            Ok(ClaudeAnswer::Typed(Typed {
                boot_id: snapshot.boot_id.clone(),
                host_id: host,
            }))
        }
        ClaudeCall::Enter {
            idle_only,
            pane,
            typed,
        } => {
            // By the host's id, never the selected one, and only on the boot
            // the words went to: a switch or a restart gets no Enter.
            let index = find(view, Some(&typed.host_id), Repeated::Refuse, &pane)?;
            let snapshot = snapshot(view, index)?;
            if snapshot.boot_id != typed.boot_id {
                return Err(ClaudeFailure::Stale);
            }
            claude_target(snapshot, &pane, idle_only)?;
            let enter = Input::Key {
                code: ClientKeyCode::Enter,
                control: false,
            };
            send(view, index, snapshot, &pane, enter)?;
            Ok(ClaudeAnswer::Entered)
        }
    }
}

fn find(
    view: &crate::window::HerdrWindow,
    host: Option<&str>,
    repeated: Repeated,
    pane: &str,
) -> Result<usize, Failure> {
    endpoint_for(view, host, repeated, |snapshot| {
        snapshot.panes.iter().any(|known| known.pane_id == pane)
    })
}

fn tab_of<'a>(snapshot: &'a ClientShellSnapshot, pane: &str) -> Option<&'a str> {
    snapshot
        .panes
        .iter()
        .find(|known| known.pane_id == pane)
        .map(|known| known.tab_id.as_str())
}

fn snapshot(
    view: &crate::window::HerdrWindow,
    index: usize,
) -> Result<&ClientShellSnapshot, Failure> {
    let live = if index == view.selected_endpoint {
        &view.live
    } else {
        &view.endpoints[index].live
    };
    live.snapshot.as_deref().ok_or_else(not_connected)
}

fn send(
    view: &crate::window::HerdrWindow,
    index: usize,
    snapshot: &ClientShellSnapshot,
    pane: &str,
    input: Input,
) -> Result<(), ClaudeFailure> {
    view.endpoints[index]
        .connection
        .handle
        .as_ref()
        .ok_or_else(not_connected)?
        .send_input(&snapshot.boot_id, pane, [terminal::event(input)])
        .map_err(ClaudeFailure::Send)
}
