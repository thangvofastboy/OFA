//! Favorite agent partitioning and sidebar heading.

use super::{label_text, metrics};
use crate::{
    HerdrWindow,
    config::{FontConfig, Theme},
    i18n::tr,
};
use gpui::{prelude::*, *};
use herdr_client::protocol::ClientShellAgent;

/// Stable partition placing items matching `is_fav` before the rest.
pub(super) fn partition_favorites<T>(
    items: Vec<T>,
    is_fav: impl Fn(&T) -> bool,
) -> (Vec<T>, Vec<T>) {
    let mut favs = Vec::new();
    let mut rest = Vec::new();
    for item in items {
        if is_fav(&item) {
            favs.push(item);
        } else {
            rest.push(item);
        }
    }
    (favs, rest)
}

/// Compact section header painted above favorite agent rows.
pub(super) fn favorites_heading(theme: &Theme, font: &FontConfig) -> Div {
    div()
        .debug_selector(|| "sidebar-favorites-heading".into())
        .flex()
        .items_center()
        .gap(px(5.))
        .px(px(8.))
        .pt(px(2.))
        .pb(px(3.))
        .text_size(px(metrics::label_size(font)))
        .text_color(rgb(theme.muted))
        .child(div().text_color(rgb(theme.primary())).child("★"))
        .child(label_text(tr("Favorites")))
}

impl HerdrWindow {
    /// Returns whether `agent` on endpoint `index` is starred in the current boot.
    pub(crate) fn is_favorite_agent(&self, index: usize, agent: &ClientShellAgent) -> bool {
        let Some(endpoint) = self.endpoints.get(index) else {
            return false;
        };
        let live = if index == self.selected_endpoint {
            &self.live
        } else {
            &endpoint.live
        };
        let Some(snapshot) = live.snapshot.as_deref() else {
            return false;
        };
        self.favorites
            .is_favorite(&endpoint.id, &snapshot.boot_id, &agent.pane_id)
    }
}
