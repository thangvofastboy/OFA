//! A terminal tab a tool opens: `tab.create` in the focused workspace with
//! the tool's values in its environment, then one fixed line typed into it.
//! The line never holds a value a person typed; every value reaches it
//! through the environment (see `databases::launch`). One tab opens at a
//! time. The job is fenced by the selection epoch, connection generation and
//! daemon boot it began under, as worktree scripts are, so a reply from a
//! replaced connection never types into a tab.

use crate::{HerdrWindow, NavigationTarget, worktree_scripts::created_tab};
use gpui::Context;
use herdr_client::{Method, protocol::ClientPaneInputEvent};
use std::{collections::BTreeMap, sync::Arc};

#[cfg(test)]
mod tests;

/// What the tab is for, which names it in a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Database,
    Kubernetes,
    ArgoCd,
}

impl Kind {
    fn failed(self, error: &crate::Error) -> String {
        match self {
            Self::Database => crate::i18n::trf("The database tab did not open: {}", &[error]),
            Self::Kubernetes => crate::i18n::trf("The pod's tab did not open: {}", &[error]),
            Self::ArgoCd => crate::i18n::trf("The application's tab did not open: {}", &[error]),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("another tab is still opening")]
    Busy,
    #[error("open a workspace first")]
    NoWorkspace,
    #[error("the daemon refused the tab")]
    Request(#[source] Arc<crate::Error>),
    // keep-sorted end
}

/// The tab being opened, and what to type once it is there.
pub(crate) struct Job {
    kind: Kind,
    endpoint: (u64, u64),
    endpoint_id: String,
    boot: String,
    request: String,
    line: &'static str,
}

impl HerdrWindow {
    /// Asks the daemon for a tab labelled `label` in the focused workspace,
    /// with `env` in its environment; `line` is typed into it once it exists.
    pub(crate) fn open_command_tab(
        &mut self,
        kind: Kind,
        label: &str,
        env: BTreeMap<&'static str, String>,
        line: &'static str,
    ) -> crate::Result<()> {
        if self.tool_tab.is_some() {
            return Err(Error::Busy.into());
        }
        let snapshot = self
            .live
            .snapshot
            .as_ref()
            .ok_or(crate::Error::NotConnected)?;
        let workspace = snapshot
            .focused_workspace_id
            .clone()
            .ok_or(Error::NoWorkspace)?;
        let boot = snapshot.boot_id.clone();
        let env: serde_json::Map<String, serde_json::Value> = env
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.into()))
            .collect();
        let params = serde_json::json!({
            "workspace_id": workspace,
            "label": label.trim(),
            "focus": true,
            "env": env,
        });
        let endpoint = &self.endpoints[self.selected_endpoint];
        let request = endpoint
            .connection
            .request_database(&boot, Method::TabCreate, params)?;
        self.tool_tab = Some(Job {
            kind,
            endpoint: (self.selection_epoch, endpoint.generation),
            endpoint_id: endpoint.id.clone(),
            boot,
            request,
            line,
        });
        Ok(())
    }

    /// Whether the open job still belongs to the connection it began under.
    fn tool_tab_current(&self) -> bool {
        self.tool_tab.as_ref().is_some_and(|job| {
            job.endpoint
                == (
                    self.selection_epoch,
                    self.endpoints[self.selected_endpoint].generation,
                )
                && self.live.status.is_connected()
                && self
                    .live
                    .snapshot
                    .as_ref()
                    .is_some_and(|snapshot| snapshot.boot_id == job.boot)
        })
    }

    /// Runs every frame: once the daemon has made the tab, types the line
    /// into it and shows it. A job from a replaced connection is dropped
    /// without typing anything.
    pub(crate) fn poll_tool_tab(&mut self, cx: &mut Context<Self>) {
        let Some((request, kind)) = self
            .tool_tab
            .as_ref()
            .map(|job| (job.request.clone(), job.kind))
        else {
            return;
        };
        if !self.tool_tab_current() {
            self.tool_tab = None;
            return self.tool_tab_failed(kind, crate::Error::StaleConnection, cx);
        }
        let Some((id, Some(result))) = &self.live.db_response else {
            return;
        };
        if *id != request {
            return;
        }
        let result = result.clone();
        self.live.db_response = None;
        // Cleared from the mailbox too, so later updates do not carry it; a
        // newer request's slot is left alone.
        if let Ok(mut inbox) = self.endpoints[self.selected_endpoint]
            .connection
            .inbox
            .try_lock()
            && inbox
                .db_response
                .as_ref()
                .is_some_and(|(id, _)| *id == request)
        {
            inbox.db_response = None;
        }
        let Some(job) = self.tool_tab.take() else {
            return;
        };
        let created = result
            .map_err(|error| Error::Request(error).into())
            .and_then(|response| created_tab(&response));
        let (tab, pane) = match created {
            Ok(created) => created,
            Err(error) => return self.tool_tab_failed(kind, error, cx),
        };
        let typed = self.endpoints[self.selected_endpoint]
            .connection
            .handle
            .as_ref()
            .ok_or(crate::Error::NotConnected)
            .and_then(|handle| {
                Ok(handle.send_input(
                    &job.boot,
                    &pane,
                    [
                        ClientPaneInputEvent::TextCommit(job.line.into()),
                        crate::menu::enter_key(),
                    ],
                )?)
            });
        if let Err(error) = typed {
            return self.tool_tab_failed(kind, error, cx);
        }
        self.navigate_endpoint(&job.endpoint_id, NavigationTarget::Tab(&tab), cx);
    }

    pub(crate) fn tool_tab_failed(
        &mut self,
        kind: Kind,
        error: crate::Error,
        cx: &mut Context<Self>,
    ) {
        self.show_flash(crate::window::Flash::warning(kind.failed(&error)), cx);
    }
}
