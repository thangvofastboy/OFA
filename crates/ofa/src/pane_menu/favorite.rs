//! Toggles whether an agent pane is pinned to favorites from its context menu.

use super::Target;
use crate::{HerdrWindow, agent_favorites::AgentFavorites};
use gpui::{Context, Window};

impl HerdrWindow {
    pub(super) fn toggle_favorite_from_menu(
        &mut self,
        target: &Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let endpoint = self.endpoints[self.selected_endpoint].id.clone();
        AgentFavorites::toggle(cx, &endpoint, &target.boot, &target.pane);
        self.dismiss_menu(window, cx);
    }
}
