//! Background worktree creation: `New worktree` submits into the daemon's
//! dedicated `worktree_response` slot and dismisses the dialog immediately so
//! the user can keep working while `git worktree add` runs.

use crate::i18n::{tr, trf};
use crate::{HerdrWindow, NavigationTarget};
use gpui::*;
use herdr_client::{Method, protocol::ClientShellWorktree};

/// A `worktree.create` running in the background after the dialog closed.
#[derive(Clone, Debug)]
pub(crate) struct PendingCreation {
    pub(crate) request_id: String,
    pub(crate) endpoint_id: String,
    pub(crate) generation: u64,
    pub(crate) boot_id: String,
    pub(crate) repo_key: Option<String>,
    pub(crate) repo_label: String,
    pub(crate) label: String,
    pub(crate) dispatch_repo: Option<String>,
    pub(crate) endpoint_target: (u64, u64),
    pub(crate) target_worktree: Option<ClientShellWorktree>,
}

impl HerdrWindow {
    /// Queues `worktree.create` in the dedicated background slot so the dialog
    /// can dismiss immediately and the sidebar can show progress.
    pub(super) fn start_background_creation(
        &mut self,
        boot_id: String,
        target_label: String,
        target_worktree: Option<ClientShellWorktree>,
        method: Method,
        params: serde_json::Value,
    ) -> crate::Result<()> {
        let endpoint = &self.endpoints[self.selected_endpoint];
        if self
            .pending_creations
            .iter()
            .any(|pending| pending.endpoint_id == endpoint.id)
        {
            return Err(crate::Error::WorktreeBusy);
        }
        let label = params["label"]
            .as_str()
            .or_else(|| params["branch"].as_str())
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map_or_else(|| tr("New worktree").to_owned(), str::to_owned);
        let request_id = endpoint
            .connection
            .request_worktree(&boot_id, method, params)?;
        self.pending_creations.push(PendingCreation {
            request_id,
            endpoint_id: endpoint.id.clone(),
            generation: endpoint.generation,
            boot_id,
            repo_key: target_worktree.as_ref().map(|tree| tree.key.clone()),
            repo_label: target_worktree
                .as_ref()
                .map_or(target_label, |tree| tree.label.clone()),
            label,
            dispatch_repo: self.menu.dispatch_repo(),
            endpoint_target: self.menu.endpoint_target,
            target_worktree,
        });
        self.menu.error = None;
        if let Some(source) = &mut self.menu.worktree {
            source.superseded();
        }
        Ok(())
    }

    /// Completes or drops any background worktree creations whose endpoint
    /// answered or disconnected.
    pub(super) fn poll_pending_creations(&mut self, cx: &mut Context<Self>) {
        let mut index = 0;
        while index < self.pending_creations.len() {
            let endpoint_id = self.pending_creations[index].endpoint_id.clone();
            let generation = self.pending_creations[index].generation;
            let boot_id = self.pending_creations[index].boot_id.clone();
            let request_id = self.pending_creations[index].request_id.clone();

            let Some(ep_idx) = self.endpoints.iter().position(|e| e.id == endpoint_id) else {
                let pending = self.pending_creations.remove(index);
                self.show_flash(
                    crate::window::Flash::warning(trf(
                        "New worktree {}: disconnected",
                        &[&pending.label],
                    )),
                    cx,
                );
                cx.notify();
                continue;
            };
            let selected = ep_idx == self.selected_endpoint;
            let live = if selected {
                &self.live
            } else {
                &self.endpoints[ep_idx].live
            };
            let still_live = self.endpoints[ep_idx].generation == generation
                && live.status.is_connected()
                && live
                    .snapshot
                    .as_ref()
                    .is_some_and(|snapshot| snapshot.boot_id == boot_id);
            if !still_live {
                let pending = self.pending_creations.remove(index);
                self.show_flash(
                    crate::window::Flash::warning(trf(
                        "New worktree {}: disconnected",
                        &[&pending.label],
                    )),
                    cx,
                );
                cx.notify();
                continue;
            }
            let Some((id, Some(result))) = &live.worktree_response else {
                index += 1;
                continue;
            };
            if id != &request_id {
                index += 1;
                continue;
            }
            let result = result.clone();
            let pending = self.pending_creations.remove(index);
            if selected {
                self.live.worktree_response = None;
            }
            self.endpoints[ep_idx].live.worktree_response = None;
            if let Ok(mut inbox) = self.endpoints[ep_idx].connection.inbox.try_lock()
                && inbox
                    .worktree_response
                    .as_ref()
                    .is_some_and(|(slot_id, _)| *slot_id == request_id)
            {
                inbox.worktree_response = None;
            }
            self.apply_background_creation(ep_idx, pending, result, cx);
            cx.notify();
        }
    }

    fn apply_background_creation(
        &mut self,
        ep_idx: usize,
        pending: PendingCreation,
        result: crate::state::DialogResponse,
        cx: &mut Context<Self>,
    ) {
        let response = match result {
            Ok(response) => response,
            Err(error) => {
                self.show_flash(
                    crate::window::Flash::warning(trf("New worktree: {}", &[&error])),
                    cx,
                );
                return;
            }
        };
        if let Some(error) = response.get("error").filter(|e| !e.is_null()) {
            let (code, message) = crate::menu::endpoint_error(error);
            let formatted = format!("{code}: {message}");
            self.show_flash(
                crate::window::Flash::warning(trf("New worktree: {}", &[&formatted])),
                cx,
            );
            return;
        }
        let result = &response["result"];
        let created = (result["type"] == "worktree_created")
            .then(|| result["workspace"]["workspace_id"].as_str())
            .flatten()
            .filter(|id| !id.is_empty())
            .map(str::to_owned);
        let Some(created) = created else {
            self.show_flash(
                crate::window::Flash::warning(tr(
                    "Unexpected daemon response. Review current workspace state before retrying.",
                )),
                cx,
            );
            return;
        };
        if let Some(repo) = &pending.dispatch_repo {
            let endpoint = pending.endpoint_id.clone();
            crate::dispatch::History::update(cx, |history| history.record(repo, &endpoint));
        }
        if let Some(group) = &pending.repo_key {
            if ep_idx == 0 {
                self.collapsed_repos.remove(group);
            } else if let Some(endpoint) = self.endpoints.get_mut(ep_idx) {
                endpoint.collapsed_repos.remove(group);
            }
        }
        self.navigate_endpoint(
            &pending.endpoint_id,
            NavigationTarget::Workspace(&created),
            cx,
        );
        if let Some(launch) = background_setup_launch(&pending, result, &created)
            && let Err(error) = self.start_worktree_script(launch, cx)
        {
            self.show_flash(
                crate::window::Flash::warning(trf("The setup script did not start: {}", &[&error])),
                cx,
            );
        }
    }
}

fn background_setup_launch(
    pending: &PendingCreation,
    result: &serde_json::Value,
    workspace: &str,
) -> Option<crate::worktree_scripts::Launch> {
    let tree = &result["workspace"]["worktree"];
    let text = |value: &serde_json::Value| {
        value
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let path = text(&tree["checkout_path"])?;
    let known = pending.target_worktree.as_ref();
    Some(crate::worktree_scripts::Launch {
        kind: crate::worktree_scripts::ScriptKind::Setup,
        endpoint: pending.endpoint_target,
        endpoint_id: pending.endpoint_id.clone(),
        boot: pending.boot_id.clone(),
        workspace: workspace.to_owned(),
        repo: known
            .map(|tree| tree.label.clone())
            .or_else(|| text(&tree["repo_name"]))
            .unwrap_or_else(|| pending.repo_label.clone()),
        repo_key: known
            .map(|tree| tree.key.clone())
            .or_else(|| text(&tree["repo_key"]))?,
        checkout: Some(crate::worktree_scripts::Checkout {
            path,
            root: text(&tree["repo_root"]),
        }),
        force: false,
        requested: false,
    })
}
