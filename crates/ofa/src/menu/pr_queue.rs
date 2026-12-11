//! Confirmation dialog for adding the focused branch's open pull request
//! to GitHub's merge queue (`enqueuePullRequest`, head-pinned).

use super::{Page, accent, git::Row};
use crate::{
    HerdrWindow,
    i18n::{tr, trf},
    pr_actions::{Action, Target},
};
use gpui::{prelude::*, *};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueueRefusal {
    NoPullRequest,
    NoMergeQueue,
}

impl std::fmt::Display for QueueRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoPullRequest => f.write_str("No open pull request for this branch"),
            Self::NoMergeQueue => f.write_str("not queued: the base branch has no merge queue"),
        }
    }
}

impl HerdrWindow {
    pub(crate) fn open_pr_queue(&mut self) -> Result<(), QueueRefusal> {
        let from_pr = {
            let Some(pr) = self.git_open_pull_request() else {
                return Err(QueueRefusal::NoPullRequest);
            };
            if !pr.has_merge_queue {
                return Err(QueueRefusal::NoMergeQueue);
            }
            Target::try_from(&*pr).ok()
        };
        let target = self
            .pr_actions
            .target()
            .cloned()
            .or(from_pr)
            .ok_or(QueueRefusal::NoPullRequest)?;
        self.pr_actions.track(Some(target.clone()));
        self.menu.page = Some(Page::PrQueue);
        self.menu.error = None;
        self.menu.merge_target = Some(target);
        Ok(())
    }

    pub(super) fn submit_pr_queue(&mut self, cx: &mut Context<Self>) {
        let result = (|| {
            if self.menu.merge_target.is_none()
                || self.menu.merge_target.as_ref() != self.pr_actions.target()
            {
                return Err(crate::Error::PrMergeChanged);
            }
            let token = self.pr_token().ok_or(crate::Error::GitHubAuthentication)?;
            let gate = self.pr_gate(cx);
            self.pr_actions.start(Action::Queue, &[], token, gate)
        })();
        match result {
            Ok(()) => {
                self.menu.error = None;
                self.menu.merge_target = None;
                self.menu.page = Some(Page::Git);
            }
            Err(error) => self.menu.error = Some(error.to_string()),
        }
        cx.notify();
    }

    pub(super) fn render_pr_queue(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let pr = self.git_open_pull_request();
        let mut body = div().flex().flex_col().gap(px(8.)).px(px(16.)).py(px(12.));
        if let Some(pr) = pr {
            body = body.child(
                div()
                    .debug_selector(|| "pr-queue-branches".into())
                    .text_color(rgb(theme.muted))
                    .child(crate::sidebar::label_text(&trf(
                        "Queue {} for {}",
                        &[&pr.head_ref_name, &pr.base_ref_name],
                    ))),
            );
            for (heading, label) in [
                (tr("Review"), pr.review().to_owned()),
                (tr("Merge"), pr.merge_status().to_owned()),
                (tr("Checks"), pr.checks_summary.clone()),
            ] {
                body = body.child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .child(
                            div()
                                .w(px(56.))
                                .flex_none()
                                .text_color(rgb(theme.muted))
                                .child(heading),
                        )
                        .child(div().flex_1().min_w_0().child(label)),
                );
            }
            if let Some(label) = pr.queued_label() {
                body = body.child(
                    div()
                        .text_color(accent(theme))
                        .child(trf("Currently {}", &[&label])),
                );
            }
        }
        if let Some(error) = self.pr_dialog_error() {
            body = body.child(error);
        }
        let armed = self.pr_actions.running().is_none() && self.menu.merge_target.is_some();
        div()
            .flex()
            .flex_col()
            .child(self.pr_dialog_header(Row::Merge, tr("Add to merge queue")))
            .child(body)
            .child(
                self.pr_footer().child(self.pr_back_button(cx)).child(
                    self.pr_button("pr-queue-confirm", tr("Add to merge queue"), armed)
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.submit_pr_queue(cx);
                        })),
                ),
            )
    }
}
