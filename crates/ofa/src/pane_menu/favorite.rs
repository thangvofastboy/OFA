//! The pane menu's favorite row: stars the agent in the pane, or unstars it,
//! on the selected host (`agent_favorites`).

use super::Target;
use crate::HerdrWindow;
use gpui::{Context, Window};

impl HerdrWindow {
    pub(super) fn toggle_pane_favorite(
        &mut self,
        target: &Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(favorite) = target.favorite {
            self.star_agent(self.selected_endpoint, &target.pane, !favorite, cx);
        }
        self.dismiss_menu(window, cx);
    }
}

#[cfg(test)]
mod tests;
