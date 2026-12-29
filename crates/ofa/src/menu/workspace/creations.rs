// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/menu/workspace/creations.rs.
// Changes: one create step read from the asking connection's own mailbox; no reuse, landing, command line or progress mark.
//! Worktrees created in the background. The New worktree dialog closes as
//! soon as Herdr is asked; each creation then shows in the sidebar, under
//! the workspace it was asked from, until Herdr answers. A refusal stays on
//! that row with Retry and Dismiss.
//!
//! Herdr answers `worktree.create` only once `git worktree add` has
//! finished, which takes seconds on a large repository. The request asks
//! Herdr to leave its focus alone, and this window moves to the new checkout
//! only if the user is still on the tab and pane they asked from.

use super::{NewWorktreeUnavailable, WorkspaceTarget};
use crate::i18n::{tr, trf};
use crate::menu::page::WorkspaceAction;
use crate::state::{DialogResponse, LiveState};
use crate::{HerdrWindow, NavigationTarget, menu::endpoint_error};
use gpui::Context;
use herdr_client::Method;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("A worktree is already being created on this device. Wait for it to finish.")]
    Busy,
    #[error("{}", .0.message())]
    Unavailable(NewWorktreeUnavailable),
}

/// The window's creations, oldest first.
#[derive(Default)]
pub(crate) struct Creations {
    items: Vec<Creation>,
    next: u64,
}

pub(crate) struct Creation {
    key: u64,
    endpoint_id: String,
    /// The workspace row the creation shows under.
    anchor: String,
    label: String,
    started: Instant,
    /// The whole seconds last drawn, so the row redraws once a second.
    shown: u64,
    phase: Phase,
    /// The request in `inbox`'s creation slot, until answered.
    request: Option<String>,
    /// The mailbox of the connection the request went to. A reconnect or a
    /// group terminal swap gives the endpoint another one, but the answer
    /// still lands here; once this one is dropped it can never answer.
    inbox: Weak<Mutex<LiveState>>,
    /// Sent again as it is by Retry, so a chosen base commit stays chosen.
    params: serde_json::Value,
    target: WorkspaceTarget,
    /// The repository the host picker ranks hosts for.
    history: Option<String>,
    front: Front,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    /// Herdr runs `git worktree add`.
    Creating,
    Failed(String),
}

/// Where the user is in the window. Moving to another device, tab or pane
/// counts as moving away.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Front {
    endpoint: String,
    /// A restarted daemon may reuse the same ids for other things.
    boot: Option<String>,
    workspace: Option<String>,
    tab: Option<String>,
    pane: Option<String>,
}

/// What a creation's mailbox holds for it.
enum Mailbox {
    Waiting,
    Answered(DialogResponse),
    /// The connection is gone or down, so the request will never be answered.
    Lost,
}

impl Creations {
    /// The creations shown under `anchor` on `endpoint_id`.
    pub(crate) fn under<'a>(
        &'a self,
        endpoint_id: &'a str,
        anchor: &'a str,
    ) -> impl Iterator<Item = &'a Creation> {
        self.items
            .iter()
            .filter(move |item| item.endpoint_id == endpoint_id && item.anchor == anchor)
    }

    /// Whether a creation still waits on `endpoint_id`: its connection's
    /// creation slot holds one answer at a time.
    pub(crate) fn busy(&self, endpoint_id: &str) -> bool {
        self.items
            .iter()
            .any(|item| item.endpoint_id == endpoint_id && item.phase == Phase::Creating)
    }

    fn get_mut(&mut self, key: u64) -> Option<&mut Creation> {
        self.items.iter_mut().find(|item| item.key == key)
    }

    fn remove(&mut self, key: u64) -> Option<Creation> {
        let index = self.items.iter().position(|item| item.key == key)?;
        Some(self.items.remove(index))
    }
}

impl Creation {
    pub(crate) fn key(&self) -> u64 {
        self.key
    }

    pub(crate) fn label(&self) -> &str {
        &self.label
    }

    pub(crate) fn phase(&self) -> &Phase {
        &self.phase
    }

    pub(crate) fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    fn fail(&mut self, error: String) {
        tracing::warn!(
            category = "worktree_create",
            elapsed_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX),
            "Worktree creation failed"
        );
        self.request = None;
        self.phase = Phase::Failed(error);
    }
}

/// Take `request`'s answer from `inbox` if it has arrived. A busy mailbox is
/// read on a later tick rather than waited on.
fn take_answer(inbox: &Weak<Mutex<LiveState>>, request: &str) -> Mailbox {
    let Some(inbox) = inbox.upgrade() else {
        return Mailbox::Lost;
    };
    let Ok(mut state) = inbox.try_lock() else {
        return Mailbox::Waiting;
    };
    let pending = state
        .creation_response
        .as_mut()
        .filter(|(id, _)| id.as_str() == request)
        .map(|(_, answer)| answer.take());
    match pending {
        Some(Some(answer)) => {
            // Not cloned into every later update once read.
            state.creation_response = None;
            Mailbox::Answered(answer)
        }
        // A rejection on the way down is an answer; a mailbox that went down
        // without one still cannot be answered by a later connection.
        Some(None) if state.status.is_connected() => Mailbox::Waiting,
        _ => Mailbox::Lost,
    }
}

/// The workspace a `worktree.create` answer made, or why there is none.
fn created_workspace(response: &serde_json::Value) -> Result<String, String> {
    if let Some(error) = response.get("error").filter(|error| !error.is_null()) {
        let (code, message) = endpoint_error(error);
        return Err(format!("{code}: {message}"));
    }
    let result = &response["result"];
    (result["type"] == "worktree_created")
        .then(|| result["workspace"]["workspace_id"].as_str())
        .flatten()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            tr("Unexpected daemon response. Review current workspace state before retrying.")
                .to_owned()
        })
}

impl HerdrWindow {
    /// Where the user is in this window now.
    fn front(&self) -> Front {
        let snapshot = self.live.snapshot.as_deref();
        Front {
            endpoint: self.endpoints[self.selected_endpoint].id.clone(),
            boot: snapshot.map(|snapshot| snapshot.boot_id.clone()),
            workspace: snapshot.and_then(|snapshot| snapshot.focused_workspace_id.clone()),
            tab: snapshot.and_then(|snapshot| snapshot.focused_tab_id.clone()),
            pane: snapshot.and_then(|snapshot| snapshot.focused_pane_id.clone()),
        }
    }

    /// Asks the selected Herdr for a new worktree of the repository open in
    /// `workspace_id`, on `branch` (Herdr names one when it is empty), as the
    /// New worktree dialog would for that workspace, for a paired device. The
    /// window keeps its focus; the sidebar shows the creation. Answers the
    /// label the sidebar shows.
    pub(crate) fn new_worktree_from(
        &mut self,
        workspace_id: &str,
        branch: &str,
    ) -> crate::Result<String> {
        if !self.input_ready() {
            return Err(Error::Unavailable(NewWorktreeUnavailable::Disconnected).into());
        }
        let snapshot = self
            .live
            .snapshot
            .as_deref()
            .ok_or(Error::Unavailable(NewWorktreeUnavailable::Disconnected))?;
        let workspace = snapshot
            .workspaces
            .iter()
            .find(|workspace| workspace.workspace_id == workspace_id)
            .ok_or(Error::Unavailable(NewWorktreeUnavailable::NoWorkspace))?;
        let target =
            WorkspaceTarget::for_new_worktree(snapshot, workspace).map_err(Error::Unavailable)?;
        let (_, params) = target.request(snapshot, WorkspaceAction::NewWorktree, branch.trim())?;
        let boot = target.boot_id.clone();
        self.create_in_background(&boot, params, target)?;
        Ok(match branch.trim() {
            "" => tr("New worktree").to_owned(),
            branch => branch.to_owned(),
        })
    }

    /// Ask the selected Herdr for the new checkout the dialog's `target`
    /// names. The caller closes the dialog: the sidebar follows from here.
    pub(in crate::menu) fn create_in_background(
        &mut self,
        boot: &str,
        mut params: serde_json::Value,
        target: WorkspaceTarget,
    ) -> crate::Result<()> {
        let endpoint = &self.endpoints[self.selected_endpoint];
        if self.creations.busy(&endpoint.id) {
            return Err(Error::Busy.into());
        }
        // Herdr keeps its own focus; this window follows once it is ready.
        params["focus"] = false.into();
        let request =
            endpoint
                .connection
                .request_creation(boot, Method::WorktreeCreate, params.clone())?;
        let (endpoint_id, inbox) = (
            endpoint.id.clone(),
            Arc::downgrade(&endpoint.connection.inbox),
        );
        let text = |key: &str| {
            params[key]
                .as_str()
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let label = text("label")
            .or_else(|| text("branch"))
            .unwrap_or_else(|| tr("New worktree").to_owned());
        let group = target.worktree.as_ref().map(|tree| tree.key.clone());
        tracing::info!(category = "worktree_create", "Worktree creation requested");
        let item = Creation {
            key: self.creations.next,
            endpoint_id,
            anchor: target.id.clone(),
            label,
            started: Instant::now(),
            shown: 0,
            phase: Phase::Creating,
            request: Some(request),
            inbox,
            params,
            target,
            history: self.menu.dispatch_repo(),
            front: self.front(),
        };
        self.creations.next += 1;
        self.creations.items.push(item);
        // A folded group would hide the row that follows the creation.
        if let Some(group) = group {
            self.collapsed_repos_mut().remove(&group);
        }
        Ok(())
    }

    /// Follow every creation's answer, and redraw a waiting row once a second.
    pub(crate) fn poll_creations(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        let mut answered = Vec::new();
        for item in &mut self.creations.items {
            if item.phase == Phase::Creating {
                let seconds = item.started.elapsed().as_secs();
                changed |= std::mem::replace(&mut item.shown, seconds) != seconds;
            }
            let Some(request) = &item.request else {
                continue;
            };
            match take_answer(&item.inbox, request) {
                Mailbox::Waiting => {}
                Mailbox::Answered(answer) => {
                    item.request = None;
                    answered.push((item.key, answer));
                }
                Mailbox::Lost => {
                    item.fail(
                        tr("The connection was lost before Herdr answered. Retry to ask again.")
                            .to_owned(),
                    );
                    changed = true;
                }
            }
        }
        for (key, answer) in answered {
            self.creation_answered(key, answer, cx);
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    /// Start what follows a created checkout: its setup script, and this
    /// window's focus if the user is still where they asked from.
    fn creation_answered(&mut self, key: u64, answer: DialogResponse, cx: &mut Context<Self>) {
        let created = answer
            .map_err(|error| error.to_string())
            .and_then(|response| created_workspace(&response).map(|id| (response, id)));
        let (response, workspace) = match created {
            Ok(created) => created,
            Err(error) => {
                // The row may be too narrow for the whole refusal.
                self.local_error = Some(trf("New worktree: {}", &[&error]));
                if let Some(item) = self.creations.get_mut(key) {
                    item.fail(error);
                }
                return;
            }
        };
        let Some(item) = self.creations.remove(key) else {
            return;
        };
        tracing::info!(
            category = "worktree_create",
            elapsed_ms = u64::try_from(item.started.elapsed().as_millis()).unwrap_or(u64::MAX),
            "Worktree ready"
        );
        if let Some(repo) = &item.history {
            crate::dispatch::History::update(cx, |history| history.record(repo, &item.endpoint_id));
        }
        // The setup script runs on the shown device's connection, to the
        // daemon that made the checkout.
        let shown = item.endpoint_id == self.endpoints[self.selected_endpoint].id
            && self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.boot_id == item.target.boot_id);
        let fence = (
            self.selection_epoch,
            self.endpoints[self.selected_endpoint].generation,
        );
        // By now the user may be typing somewhere else.
        let follow = self.menu.page.is_none() && self.front() == item.front;
        let setup = shown
            .then(|| self.setup_launch(&item.target, fence, &response["result"], &workspace))
            .flatten()
            .map(|launch| crate::worktree_scripts::Launch { follow, ..launch });
        if follow {
            self.navigate_endpoint(
                &item.endpoint_id,
                NavigationTarget::Workspace(&workspace),
                cx,
            );
        }
        if let Some(launch) = setup
            && let Err(error) = self.start_worktree_script(launch, cx)
        {
            self.local_error = Some(trf("The setup script did not start: {}", &[&error]));
        }
    }

    /// Ask again for a creation that failed. Only the user's press sends it;
    /// nothing is replayed on its own.
    pub(crate) fn retry_creation(&mut self, key: u64, cx: &mut Context<Self>) {
        let sent = self.resend_creation(key);
        let front = self.front();
        if let Some(item) = self.creations.get_mut(key) {
            match sent {
                Ok((request, inbox, target)) => {
                    item.request = Some(request);
                    item.inbox = inbox;
                    item.target = target;
                    item.front = front;
                    item.started = Instant::now();
                    item.shown = 0;
                    item.phase = Phase::Creating;
                }
                Err(error) => item.fail(error.to_string()),
            }
        }
        cx.notify();
    }

    fn resend_creation(
        &self,
        key: u64,
    ) -> crate::Result<(String, Weak<Mutex<LiveState>>, WorkspaceTarget)> {
        let item = self
            .creations
            .items
            .iter()
            .find(|item| item.key == key)
            .ok_or(crate::Error::StaleWorkspace)?;
        let endpoint = &self.endpoints[self.selected_endpoint];
        if endpoint.id != item.endpoint_id || !self.live.status.is_connected() {
            return Err(crate::Error::StaleConnection);
        }
        if self.creations.busy(&endpoint.id) {
            return Err(Error::Busy.into());
        }
        let snapshot = self
            .live
            .snapshot
            .as_ref()
            .ok_or(crate::Error::NoSnapshot)?;
        // After a reconnect or daemon restart the request still names the
        // same repository only if the workspace it came from does.
        let mut target = item.target.clone();
        target.boot_id.clone_from(&snapshot.boot_id);
        target.validate_repository(snapshot)?;
        let request = endpoint.connection.request_creation(
            &snapshot.boot_id,
            Method::WorktreeCreate,
            item.params.clone(),
        )?;
        Ok((request, Arc::downgrade(&endpoint.connection.inbox), target))
    }

    /// Forget a failed creation's row. One still waiting has no Dismiss.
    pub(crate) fn dismiss_creation(&mut self, key: u64, cx: &mut Context<Self>) {
        self.creations
            .items
            .retain(|item| item.key != key || item.phase == Phase::Creating);
        cx.notify();
    }
}

/// Rows for tests that draw the sidebar without a daemon.
#[cfg(test)]
impl Creations {
    pub(crate) fn fixture(
        &mut self,
        endpoint_id: &str,
        snapshot: &herdr_client::protocol::ClientShellSnapshot,
        workspace: usize,
        label: &str,
        phase: Phase,
    ) {
        let workspace = &snapshot.workspaces[workspace];
        self.items.push(Creation {
            key: self.next,
            endpoint_id: endpoint_id.to_owned(),
            anchor: workspace.workspace_id.clone(),
            label: label.to_owned(),
            started: Instant::now(),
            shown: 0,
            phase,
            request: None,
            inbox: Weak::new(),
            params: serde_json::Value::Null,
            target: WorkspaceTarget::new(snapshot, workspace),
            history: None,
            front: Front {
                endpoint: endpoint_id.to_owned(),
                boot: None,
                workspace: None,
                tab: None,
                pane: None,
            },
        });
        self.next += 1;
    }
}
