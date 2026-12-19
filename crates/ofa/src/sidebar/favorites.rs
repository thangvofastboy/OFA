// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86:
// crates/sheprd-gpui/src/sidebar/agents/favorites.rs and src/sidebar/render/agent_rows.rs.
// Changes: favorites are lifted above the user's groups; the row's text yields to the star.
//! Favorite agents in the agents panel: listed first, above the groups,
//! under their own heading, each with a star that unstars it. The store is
//! `crate::agent_favorites`.

use super::{cell::RowContext, layout::SidebarLook, render::header};
use crate::{HerdrWindow, i18n::trk};
use gpui::{prelude::*, *};

/// The room the star at a row's top end takes: its slot and the inset
/// before it.
const STAR_SLOT: f32 = 16.;
/// The star's icon.
const STAR: &str = "icons/star.svg";

/// What goes above an agent row as the list passes from favorites to the
/// rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    /// Over the first favorite.
    Heading,
    /// Under the last favorite, over the first other row.
    Rule,
}

/// Where the list stands among favorites, so each mark is painted once.
#[derive(Debug, Default)]
pub(super) struct Marks {
    started: bool,
    in_favorites: bool,
}

impl Marks {
    /// The mark above the next row, which is a favorite or not.
    pub(super) fn next(&mut self, favorite: bool) -> Option<Mark> {
        let first = !self.started;
        self.started = true;
        let mark = match (first, self.in_favorites, favorite) {
            (true, _, true) => Some(Mark::Heading),
            (false, true, false) => Some(Mark::Rule),
            _ => None,
        };
        self.in_favorites = favorite;
        mark
    }
}

impl HerdrWindow {
    /// The heading over the favorites, or the rule under them.
    pub(super) fn favorites_mark(&self, mark: Mark, look: SidebarLook) -> Div {
        match mark {
            Mark::Heading => header(trk("Favorites"), &self.config.sidebar, &self.theme, look),
            Mark::Rule => div()
                .debug_selector(|| "agent-favorites-rule".into())
                .flex_none()
                .my_1()
                .mx_2()
                .h(px(1.))
                .bg(rgb(self.theme.active)),
        }
    }

    /// `row_cx` narrowed by the star's slot, so a favorite's text ends
    /// before the star.
    pub(super) fn star_row_cx<'a>(&self, row_cx: &RowContext<'a>) -> RowContext<'a> {
        RowContext {
            width: row_cx.width - STAR_SLOT,
            ..*row_cx
        }
    }

    /// The star at the top end of a favorite agent's row, which unstars it;
    /// the caller knows the agent is a favorite.
    pub(super) fn agent_star(
        &self,
        index: usize,
        pane: &str,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let endpoint = self.endpoints.get(index)?.id.clone();
        let selector = format!("agent-star-{endpoint}-{pane}");
        let pane = pane.to_owned();
        Some(
            div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector.clone())
                .absolute()
                .top(px(2.))
                .right(px(2.))
                .size(px(14.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(crate::config::corners::control()))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(self.theme.active)))
                .child(
                    svg()
                        .path(STAR)
                        .size(px(10.))
                        .text_color(rgb(self.theme.palette[3])),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    // The row under the star opens its agent on click.
                    cx.stop_propagation();
                    if let Some(index) = this.endpoints.iter().position(|e| e.id == endpoint) {
                        this.star_agent(index, &pane, false, cx);
                    }
                })),
        )
    }
}

#[cfg(test)]
mod tests;
