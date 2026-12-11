//! Sidebar progress row for a worktree creation running in the background.

use super::{cell::RowContext, label_text, line_height};
use crate::HerdrWindow;
use crate::i18n::trf;
use gpui::{prelude::*, *};

impl HerdrWindow {
    /// Appends muted placeholder rows for active background worktree creations on `endpoint_id`.
    pub(super) fn append_creation_rows(
        &self,
        mut spaces: Stateful<Div>,
        endpoint_id: &str,
        row_cx: &RowContext,
        space_rows: &mut usize,
    ) -> Stateful<Div> {
        let content_x = row_cx.look.content_x();
        let left =
            content_x + row_cx.nest + row_cx.indicators.width(row_cx.font) + row_cx.look.spacing();
        let theme = row_cx.theme;
        let height = line_height(row_cx.font) + 6.;
        for pending in &self.pending_creations {
            if pending.endpoint_id != endpoint_id {
                continue;
            }
            let selector = format!("creating-worktree-{}", pending.request_id);
            let label = trf("Creating {}...", &[&pending.label]);
            *space_rows += 1;
            spaces = spaces.child(
                div()
                    .debug_selector(move || selector.clone())
                    .h(px(height))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(row_cx.look.spacing()))
                    .pl(px(left))
                    .pr(px(content_x))
                    .text_color(rgb(theme.muted))
                    .child("…")
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(label_text(&label)),
                    ),
            );
        }
        spaces
    }
}
