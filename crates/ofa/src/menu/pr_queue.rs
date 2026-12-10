// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/menu/pr_queue.rs.
// Changes: add only (no leaving the queue); `tr` strings; the queue entry goes through `pr_actions`.
//! The Git popup's merge queue confirmation: adding the focused branch's pull
//! request to its base branch's merge queue. Also how `ofa pr merge` and
//! `ofa pr queue` open this dialog or the merge one, which the user confirms;
//! nothing is sent until they do.
use super::{Page, git::Row};
use crate::i18n::{tr, trf};
use crate::{HerdrWindow, pr_actions::Action, pull_request::MergeMethod};
use gpui::{prelude::*, *};

/// A dialog a command opens on the focused branch's pull request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
pub(crate) enum PrChange {
    /// The merge dialog, with the method chosen when the command named one.
    Merge(Option<MergeMethod>),
    /// The merge queue confirmation.
    Queue,
}

impl HerdrWindow {
    /// Opens `change`'s dialog in the Git popup, where the user confirms.
    /// False when another menu or dialog is open, or the popup cannot open
    /// on the focused branch.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn ask_pr_change(
        &mut self,
        change: PrChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.menu.page.is_some() {
            return false;
        }
        // The titlebar's corner, where its Git button sits.
        let anchor = point(window.viewport_size().width - px(24.), px(24.));
        self.open_git_menu(anchor, window, cx);
        if self.menu.page != Some(Page::Git) {
            return false;
        }
        match change {
            PrChange::Merge(method) => {
                self.open_pr_merge();
                if method.is_some() {
                    self.menu.merge_method = method;
                }
            }
            PrChange::Queue => self.open_pr_queue(),
        }
        self.menu.asked_by_command = true;
        cx.notify();
        true
    }

    pub(super) fn open_pr_queue(&mut self) {
        self.menu.page = Some(Page::PrQueue);
        self.menu.asked_by_command = false;
        self.menu.error = None;
        self.menu.merge_target = self.pr_actions.target().cloned();
    }

    /// The confirmation itself, only for the head the dialog was opened with.
    pub(super) fn submit_pr_queue(&mut self, cx: &mut Context<Self>) {
        let result = (|| {
            if self.menu.merge_target.is_none()
                || self.menu.merge_target.as_ref() != self.pr_actions.target()
            {
                return Err(crate::Error::PrMergeChanged);
            }
            // Only a pull request known to have a queue is queued.
            let pr = self
                .git_open_pull_request()
                .ok_or(crate::Error::PrActionTarget)?;
            crate::pr_actions::queue::queue_refusal(&pr)?;
            drop(pr);
            let token = self.pr_token().ok_or(crate::Error::GitHubAuthentication)?;
            let gate = self.pr_gate(cx);
            self.pr_actions.start(Action::Queue, &[], token, gate)
        })();
        match result {
            Ok(()) => {
                self.menu.error = None;
                self.menu.merge_target = None;
                self.menu.asked_by_command = false;
                self.menu.page = Some(Page::Git);
            }
            Err(error) => self.menu.error = Some(error.to_string()),
        }
        cx.notify();
    }

    pub(super) fn render_pr_queue(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let number = self
            .git_open_pull_request()
            .map(|pr| pr.number)
            .unwrap_or_default();
        // The commit the dialog was opened for, which the entry names.
        let head = self
            .menu
            .merge_target
            .as_ref()
            .map(|target| target.head().chars().take(12).collect::<String>())
            .unwrap_or_default();
        let body = trf(
            "Queues #{} at head commit {}. It merges once the queue's checks pass.",
            &[&number, &head],
        );
        let armed = self.pr_actions.running().is_none() && self.menu.merge_target.is_some();
        div()
            .flex()
            .flex_col()
            .child(self.pr_dialog_header(Row::Queue, tr("Add to the merge queue")))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .px(px(16.))
                    .py(px(12.))
                    .child(
                        div()
                            .debug_selector(|| "pr-queue-body".into())
                            .text_color(rgb(theme.muted))
                            .child(crate::sidebar::label_text(&body)),
                    )
                    .children(self.pr_dialog_error()),
            )
            .child(
                self.pr_footer().child(self.pr_back_button(cx)).child(
                    self.pr_button("pr-queue-confirm", tr("Add to queue"), armed)
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.submit_pr_queue(cx);
                        })),
                ),
            )
    }
}
