//! Opens a Claude Code command (`/mods`, `/tutien`) in a new tab. The daemon
//! has no method that runs a command in a pane, so this makes a tab with
//! `tab.create` and types one fixed line into its shell, as the worktree
//! scripts do. The line holds nothing from outside the app. Like a script
//! job, it is fenced by the selection epoch and connection generation it
//! began under, so a reply from a replaced connection types nowhere.
//!
//! One launch at a time, and none while a worktree script is starting: both
//! read the connection's single script-response slot.
use super::{Flash, HerdrWindow};
use crate::{NavigationTarget, i18n::tr, worktree_scripts::created_tab};
use gpui::Context;
use herdr_client::{Method, protocol::ClientPaneInputEvent};
use serde_json::{Value, json};

#[cfg(test)]
mod tests;

/// The Claude Code commands the right bar can open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClaudeCommand {
    Mods,
    Tutien,
}

impl ClaudeCommand {
    /// The line typed into the new tab's shell: `claude` with the command as
    /// its first prompt. Fixed text, no quotes or backslashes to misread.
    pub(crate) fn line(self) -> &'static str {
        match self {
            Self::Mods => "claude /mods",
            Self::Tutien => "claude /tutien",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Mods => "claude /mods",
            Self::Tutien => "claude /tutien",
        }
    }
}

/// The `tab.create` for a launch: in `cwd` when the focused pane has one.
pub(crate) fn tab_params(workspace: &str, cwd: Option<&str>, command: ClaudeCommand) -> Value {
    let mut params = json!({
        "workspace_id": workspace,
        "label": command.label(),
        "focus": true,
    });
    if let Some(cwd) = cwd {
        params["cwd"] = json!(cwd);
    }
    params
}

pub(crate) struct ClaudeTab {
    request: String,
    command: ClaudeCommand,
    /// Selection epoch and connection generation, as menu actions are fenced.
    endpoint: (u64, u64),
    endpoint_id: String,
    boot: String,
}

impl HerdrWindow {
    pub(crate) fn open_claude_command(&mut self, command: ClaudeCommand, cx: &mut Context<Self>) {
        if self.claude_tab.is_some() || self.worktree_script.is_some() {
            self.show_flash(Flash::warning(tr("Another tab is still opening")), cx);
            return;
        }
        let Some((boot, workspace)) = self.live.snapshot.as_ref().and_then(|snapshot| {
            Some((
                snapshot.boot_id.clone(),
                snapshot.focused_workspace_id.clone()?,
            ))
        }) else {
            self.show_flash(Flash::warning(tr("Open a workspace first")), cx);
            return;
        };
        let cwd = self.focused_checkout();
        let endpoint = &self.endpoints[self.selected_endpoint];
        let request = endpoint.connection.request_script(
            &boot,
            Method::TabCreate,
            tab_params(&workspace, cwd.as_deref(), command),
        );
        match request {
            Ok(request) => {
                self.claude_tab = Some(ClaudeTab {
                    request,
                    command,
                    endpoint: (self.selection_epoch, endpoint.generation),
                    endpoint_id: endpoint.id.clone(),
                    boot,
                });
            }
            Err(error) => self.show_flash(Flash::warning(error.to_string()), cx),
        }
    }

    /// Takes the `tab.create` answer, types the line, and shows the tab.
    pub(crate) fn poll_claude_tab(&mut self, cx: &mut Context<Self>) {
        let Some(job) = &self.claude_tab else {
            return;
        };
        let current = job.endpoint
            == (
                self.selection_epoch,
                self.endpoints[self.selected_endpoint].generation,
            )
            && self.live.status.is_connected()
            && self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.boot_id == job.boot);
        if !current {
            self.claude_tab = None;
            self.show_flash(
                Flash::warning(tr("The connection changed; nothing was opened")),
                cx,
            );
            return;
        }
        let Some((id, Some(result))) = &self.live.script_response else {
            return;
        };
        if *id != job.request {
            return;
        }
        let result = result.clone();
        let request = job.request.clone();
        self.live.script_response = None;
        if let Ok(mut inbox) = self.endpoints[self.selected_endpoint]
            .connection
            .inbox
            .try_lock()
            && inbox
                .script_response
                .as_ref()
                .is_some_and(|(id, _)| *id == request)
        {
            inbox.script_response = None;
        }
        let Some(job) = self.claude_tab.take() else {
            return;
        };
        let opened = result
            .map_err(|error| error.to_string())
            .and_then(|response| created_tab(&response).map_err(|error| error.to_string()));
        let (tab, pane) = match opened {
            Ok(created) => created,
            Err(error) => {
                self.show_flash(Flash::warning(error), cx);
                return;
            }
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
                        ClientPaneInputEvent::TextCommit(job.command.line().into()),
                        crate::menu::enter_key(),
                    ],
                )?)
            });
        if let Err(error) = typed {
            self.show_flash(Flash::warning(error.to_string()), cx);
            return;
        }
        self.navigate_endpoint(&job.endpoint_id, NavigationTarget::Tab(&tab), cx);
    }
}
