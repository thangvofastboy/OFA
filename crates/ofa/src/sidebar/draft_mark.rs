// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/sidebar/agents/drafted.rs.
// Changes: marks Herdr panes by endpoint and pane only; the text yields through a narrower row width.
//! A pencil at the end of an agent's row while its chat holds a draft not
//! sent (`crate::chat::drafts`).

use super::cell::RowContext;
use crate::HerdrWindow;
use gpui::{prelude::*, *};

/// The room the pencil at a row's bottom end takes: its slot and the inset
/// before it.
const MARK_SLOT: f32 = 16.;

impl HerdrWindow {
    /// `row_cx` narrowed by the pencil's slot when the chat of `pane` on
    /// `endpoint` holds a draft, so the row's text ends before the pencil;
    /// `None` without a draft.
    pub(super) fn draft_row_cx<'a>(
        &self,
        endpoint: &str,
        pane: &str,
        row_cx: &RowContext<'a>,
    ) -> Option<RowContext<'a>> {
        self.chat_drafted(endpoint, pane).then_some(RowContext {
            width: row_cx.width - MARK_SLOT,
            ..*row_cx
        })
    }

    /// The pencil at the bottom end of the row of `pane` on `endpoint`.
    pub(super) fn draft_pencil(&self, endpoint: &str, pane: &str) -> Div {
        let path = "icons/pencil.svg";
        div()
            .debug_selector(|| format!("agent-drafted-{endpoint}-{pane}"))
            .absolute()
            .bottom(px(2.))
            .right(px(2.))
            .size(px(14.))
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(path)
                    .size(px(10.))
                    .text_color(rgb(crate::icons::tint_for(path, self.theme.primary()))),
            )
    }
}
