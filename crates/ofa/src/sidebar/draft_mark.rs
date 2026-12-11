//! Trailing agent row marks for unsent drafts and favorites, applied once in
//! [`super::cell::Cell::row`] so every sidebar layout renders them consistently.

use super::{
    cell::{AgentRow, RowContext},
    line_height,
};
use gpui::{prelude::*, *};

/// Renders the pencil (unsent draft) and star (favorite) marks on the trailing
/// edge of an agent row, or `None` when neither applies.
pub(super) fn agent_marks(agent: &AgentRow<'_>, cx: &RowContext<'_>) -> Option<Div> {
    if !agent.drafted && !agent.favorite {
        return None;
    }
    let key = agent.key.as_str();
    let size = (line_height(cx.font) * 0.72).clamp(10., 13.);
    let row = div()
        .absolute()
        .right(px(cx.look.content_x()))
        .top(px(cx.look.row_padding() + cx.look.spacing() / 2.))
        .h(px(line_height(cx.font)))
        .flex()
        .items_center()
        .gap(px(4.));
    let row = if agent.drafted {
        row.child(
            div()
                .debug_selector(|| format!("draft-mark-{key}"))
                .size(px(size))
                .flex_none()
                .child(svg().path("icons/pencil.svg").size_full().text_color(
                    crate::icons::tint_rgba("icons/pencil.svg", rgb(cx.theme.muted)),
                )),
        )
    } else {
        row
    };
    let row = if agent.favorite {
        row.child(
            div()
                .debug_selector(|| format!("favorite-mark-{key}"))
                .text_size(px(size))
                .text_color(rgb(cx.theme.primary()))
                .child("★"),
        )
    } else {
        row
    };
    Some(row)
}
