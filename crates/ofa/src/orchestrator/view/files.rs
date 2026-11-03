//! The Files tab: every file of the focused checkout, each with the mark Git
//! gives a changed one. A row opens the file in a code tab; a changed row
//! also opens the review of the checkout's changes. The listing is read on a
//! worker when the tab is shown, so a large checkout never blocks drawing.

use super::{
    Event, OrchestratorView,
    look::{BLUE, GREEN, MAGENTA, RED, YELLOW},
};
use crate::i18n::{tr, trf};
use crate::project_files::{self, Change};
use gpui::{prelude::*, *};
use std::path::PathBuf;

/// Rows drawn at most; the filter narrows a longer listing.
const SHOWN: usize = 1_000;

fn hue(change: Change) -> usize {
    match change {
        Change::Modified => YELLOW,
        Change::Added => GREEN,
        Change::Deleted | Change::Conflicted => RED,
        Change::Renamed => MAGENTA,
        Change::Untracked => BLUE,
    }
}

impl OrchestratorView {
    /// Reads the checkout's files again, off the UI thread.
    pub(super) fn reload_files(&mut self, cx: &mut Context<Self>) {
        if self.files_loading {
            return;
        }
        // Git runs on this machine, so a checkout on another host cannot be read.
        if !matches!(
            self.request.target,
            herdr_client::ConnectTarget::Local | herdr_client::ConnectTarget::Session { .. }
        ) {
            self.files = None;
            self.files_error =
                Some(tr("The Files tab reads checkouts on this machine only.").to_owned());
            cx.notify();
            return;
        }
        self.files_loading = true;
        let checkout = self.request.checkout.clone();
        let task = cx
            .background_executor()
            .spawn(async move { project_files::read(&checkout) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.files_loading = false;
                match result {
                    Ok(listing) => {
                        this.files = Some(listing);
                        this.files_error = None;
                    }
                    Err(error) => this.files_error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The Files tab's page, scrolled inside the tab.
    pub(super) fn render_files(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let query = self.files_filter.read(cx).text().trim().to_lowercase();
        let checkout = PathBuf::from(&self.request.checkout);
        let mut page = div()
            .id("orchestrator-files")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .gap_2();
        let refresh = div()
            .id("orchestrator-files-refresh")
            .px_2()
            .py(px(3.))
            .rounded(px(crate::config::corners::small()))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.surface))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme.active)))
            .child(if self.files_loading {
                tr("Reading\u{2026}")
            } else {
                tr("Refresh")
            })
            .on_click(cx.listener(|this, _, _, cx| this.reload_files(cx)));
        let changed_only = div()
            .id("orchestrator-files-changed")
            .px_2()
            .py(px(3.))
            .rounded(px(crate::config::corners::small()))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(if self.files_changed_only {
                theme.active
            } else {
                theme.surface
            }))
            .cursor_pointer()
            .child(tr("Changed only"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.files_changed_only = !this.files_changed_only;
                cx.notify();
            }));
        page = page.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex_1().min_w_0().child(self.files_filter.clone()))
                .child(changed_only)
                .child(refresh),
        );
        if let Some(error) = &self.files_error {
            return page
                .child(div().text_color(rgb(theme.danger())).child(error.clone()))
                .into_any_element();
        }
        let Some(listing) = &self.files else {
            return page
                .child(
                    div()
                        .text_color(rgb(theme.muted))
                        .child(tr("Reading the project's files\u{2026}")),
                )
                .into_any_element();
        };
        let matching: Vec<_> = listing
            .files
            .iter()
            .filter(|entry| !self.files_changed_only || entry.change.is_some())
            .filter(|entry| query.is_empty() || entry.lower.contains(&query))
            .collect();
        let total = matching.len();
        page = page.child(
            div()
                .text_size(look.small())
                .text_color(rgb(theme.muted))
                .child(trf(
                    "{} files \u{b7} {} changed",
                    &[&listing.files.len(), &listing.changed],
                )),
        );
        for (index, entry) in matching.iter().take(SHOWN).enumerate() {
            let full = checkout.join(&entry.path);
            let open_path = full.clone();
            let review_path = entry.path.clone();
            // A deleted file has no text to open; its change is the diff.
            let deleted = entry.change == Some(Change::Deleted);
            let mut row = div()
                .id(("orchestrator-file", index))
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py(px(2.))
                .rounded_sm()
                .cursor_pointer()
                .hover(|style| style.bg(rgb(theme.active)))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(if deleted {
                        Event::OpenReviewAt {
                            path: review_path.clone(),
                        }
                    } else {
                        Event::OpenFile {
                            path: open_path.clone(),
                        }
                    });
                }));
            row = row.child(match entry.change {
                Some(change) => look.badge(change.mark(), hue(change)).into_any_element(),
                None => div().w(px(20.)).into_any_element(),
            });
            row = row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(if entry.change.is_some() {
                        theme.foreground
                    } else {
                        theme.muted
                    }))
                    .child(entry.path.clone()),
            );
            if let Some((added, removed)) = entry.lines.filter(|(a, r)| *a > 0 || *r > 0) {
                row = row.child(
                    div()
                        .flex()
                        .flex_none()
                        .gap_1()
                        .text_size(look.small())
                        .child(
                            div()
                                .text_color(rgb(theme.ink(theme.palette[2])))
                                .child(format!("+{added}")),
                        )
                        .child(
                            div()
                                .text_color(rgb(theme.ink(theme.palette[1])))
                                .child(format!("-{removed}")),
                        ),
                );
            }
            if entry.change.is_some() {
                let diff_path = entry.path.clone();
                row = row.child(
                    div()
                        .id(("orchestrator-file-diff", index))
                        .px_2()
                        .rounded_sm()
                        .border_1()
                        .border_color(rgb(theme.active))
                        .cursor_pointer()
                        .child(tr("Diff"))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.stop_propagation();
                            cx.emit(Event::OpenReviewAt {
                                path: diff_path.clone(),
                            });
                        })),
                );
            }
            page = page.child(row);
        }
        if total > SHOWN {
            page = page.child(div().text_color(rgb(theme.muted)).child(trf(
                "Showing the first {} of {} matching files. Narrow them with the filter.",
                &[&SHOWN, &total],
            )));
        }
        if listing.truncated {
            page = page.child(div().text_color(rgb(theme.muted)).child(trf(
                "The checkout has more than {} files; the first are listed.",
                &[&project_files::MAX_FILES],
            )));
        }
        page.into_any_element()
    }
}
