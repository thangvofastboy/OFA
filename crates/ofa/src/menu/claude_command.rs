//! Types a claude-swap, /mods or /tutien command into the focused Claude
//! pane. A command that changes or spends something first opens a question
//! naming the host, the tab and the exact text, and nothing is typed unless
//! the user confirms it. The checks are the phone's own (`claude_step`): the
//! words go only to the pane, boot and tab the question named, and Enter
//! follows them only on that host, after `SUBMIT_DELAY`.

use super::Page;
use crate::i18n::{tr, tr_str};
use crate::{
    HerdrWindow,
    agent_notes::SUBMIT_DELAY,
    claude_commands::{self, Danger, Rendered, Row, TypingLock},
    remote::{ApiFailure, ClaudeAnswer, ClaudeCall, ClaudeFailure, ClaudePane, claude_step},
    window::Flash,
};
use gpui::*;

mod form;
mod form_render;
mod render;

pub(crate) use form::Form;

/// Why a command was not typed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    // keep-sorted start
    #[error("Another command is being typed into Claude; try again in a moment")]
    Busy,
    #[error(transparent)]
    Command(#[from] claude_commands::Error),
    #[error("The selected host changed since this was opened; open it again")]
    HostChanged,
    #[error(
        "This command opens something on the computer running Claude, so it runs only in this computer's panes"
    )]
    HostDesktop,
    #[error("Focus a Claude agent's pane first")]
    NoPane,
    #[error("{}", failure_text(.0))]
    Pane(#[source] ClaudeFailure),
    // keep-sorted end
}

impl Error {
    /// The reason in the app's language; the Vietnamese of each message is
    /// in `i18n/vi/claude_commands.tsv`.
    pub(crate) fn shown(&self) -> String {
        shown(self.to_string())
    }
}

fn shown(text: String) -> String {
    tr_str(&text).map_or(text, str::to_owned)
}

/// The text a failed step shows: the window's own reason where it gave one,
/// already in the app's language.
fn failure_text(failure: &ClaudeFailure) -> String {
    match failure {
        ClaudeFailure::App(ApiFailure::Refused(reason) | ApiFailure::NotFound(reason)) => {
            reason.clone()
        }
        failure => shown(failure.to_string()),
    }
}

/// A command rendered and checked against its pane, ready to type.
#[derive(Debug, Clone)]
pub(crate) struct Prepared {
    /// The command opens a picker or board in the pane.
    pub(crate) opens_in_pane: bool,
    pub(crate) pane: String,
    /// The host, boot and tab the pane was found on; the words go nowhere else.
    pub(crate) place: ClaudePane,
    pub(crate) rendered: Rendered,
}

/// The question a command that changes or spends something asks first.
#[derive(Debug)]
pub(crate) struct Question {
    pub(crate) error: Option<String>,
    pub(crate) prepared: Prepared,
}

impl HerdrWindow {
    /// The selected host's id, which a command's pane was read from.
    pub(crate) fn selected_host_id(&self) -> &str {
        &self.endpoints[self.selected_endpoint].id
    }

    /// `row` with `values` in its slots, checked against `pane` on the
    /// selected host.
    pub(crate) fn prepare_claude_command(
        &self,
        row: &Row,
        values: &[&str],
        host: &str,
        pane: Option<&str>,
    ) -> Result<Prepared, Error> {
        let rendered = claude_commands::render(row, values)?;
        let endpoint = &self.endpoints[self.selected_endpoint];
        // `pane` was read from `host`'s snapshot: on another host the same
        // id can be another agent.
        if endpoint.id != host {
            return Err(Error::HostChanged);
        }
        if rendered.host_desktop && endpoint.connection.target.is_remote() {
            return Err(Error::HostDesktop);
        }
        let pane = pane.ok_or(Error::NoPane)?.to_owned();
        let found = claude_step(
            self,
            ClaudeCall::Pane {
                danger: rendered.danger,
                host: Some(endpoint.id.clone()),
                idle_only: rendered.idle_only,
                pane: pane.clone(),
            },
        );
        match found {
            Ok(ClaudeAnswer::Pane(place)) => Ok(Prepared {
                opens_in_pane: row.opens_in_pane(),
                pane,
                place,
                rendered,
            }),
            Ok(_) => Err(Error::Pane(ApiFailure::Unavailable.into())),
            Err(failure) => Err(Error::Pane(failure)),
        }
    }

    /// Types `prepared` now when it needs no question, or asks first. The
    /// palette shows an error itself, so the menu is left open on one.
    pub(crate) fn run_claude_command(
        &mut self,
        prepared: Prepared,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Error> {
        if prepared.rendered.danger == Danger::None {
            self.type_claude_command(&prepared, cx)?;
            self.dismiss_menu(window, cx);
            return Ok(());
        }
        self.dismiss_menu(window, cx);
        if !self.open_menu(window, cx) {
            return Ok(());
        }
        self.menu.claude_command = Some(Question {
            error: None,
            prepared,
        });
        self.menu.page = Some(Page::ClaudeCommand);
        cx.notify();
        Ok(())
    }

    /// Types the question's command, or keeps the question open with the
    /// reason it could not be typed.
    pub(crate) fn confirm_claude_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = &self.menu.claude_command else {
            return;
        };
        let prepared = question.prepared.clone();
        match self.type_claude_command(&prepared, cx) {
            Ok(()) => self.dismiss_menu(window, cx),
            Err(error) => {
                if let Some(question) = &mut self.menu.claude_command {
                    question.error = Some(error.shown());
                }
                cx.notify();
            }
        }
    }

    /// Types the words, focuses the pane, and presses Enter after
    /// `SUBMIT_DELAY` if the same pane on the same host and boot still
    /// takes it. The typing lock, shared with the phone, is held from the
    /// words until the Enter task ends; a command already being typed makes
    /// this one wait for the user to try again, never the UI thread.
    fn type_claude_command(
        &mut self,
        prepared: &Prepared,
        cx: &mut Context<Self>,
    ) -> Result<(), Error> {
        let Prepared {
            pane,
            place,
            rendered,
            ..
        } = prepared;
        let typing = cx
            .default_global::<TypingLock>()
            .try_hold()
            .ok_or(Error::Busy)?;
        let words = ClaudeCall::Words {
            boot_id: place.boot_id.clone(),
            host: place.host_id.clone(),
            idle_only: rendered.idle_only,
            pane: pane.clone(),
            tab_id: place.tab_id.clone(),
            text: rendered.text.clone(),
        };
        let typed = match claude_step(self, words) {
            Ok(ClaudeAnswer::Typed(typed)) => typed,
            Ok(_) => return Err(Error::Pane(ApiFailure::Unavailable.into())),
            Err(failure) => return Err(Error::Pane(failure)),
        };
        self.navigate_endpoint(&place.host_id, crate::NavigationTarget::Pane(pane), cx);
        let enter = ClaudeCall::Enter {
            idle_only: rendered.idle_only,
            pane: pane.clone(),
            typed,
        };
        let timer = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            timer.timer(SUBMIT_DELAY).await;
            this.update(cx, |this, cx| {
                if let Err(failure) = claude_step(this, enter) {
                    let flash = Flash::warning(format!(
                        "{} {}",
                        tr("The command's words are still in Claude's prompt; clear them there before pressing Enter."),
                        failure_text(&failure),
                    ));
                    this.show_flash(flash, cx);
                }
            })
            .ok();
            drop(typing);
        })
        .detach();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
