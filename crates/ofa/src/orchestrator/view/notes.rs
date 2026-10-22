//! The Notes tab: the notebook's notes, prompts for an AI, and tasks, in the
//! page `settings_window::pages::NotesPage` draws. The page is made once and
//! kept, so its filter and search survive switching tabs; showing the tab
//! reads the folder again, as another window or an editor may have changed it.

use super::OrchestratorView;
use crate::settings_window::pages::NotesPage;
use gpui::{prelude::*, *};

impl OrchestratorView {
    /// Makes the page on first use, gives it the view's current look, and
    /// refreshes its list.
    pub(super) fn ensure_notes(&mut self, cx: &mut Context<Self>) {
        let (theme, font) = (self.look.theme.clone(), self.look.ui.clone());
        match &self.notes {
            Some(page) => page.update(cx, |page, cx| {
                page.set_look(&theme, &font);
                page.reload(cx);
            }),
            None => {
                self.notes = Some(cx.new(|cx| NotesPage::new(theme, font, cx)));
            }
        }
    }

    /// The page, scrolled inside the tab. Drawn only after `ensure_notes` has
    /// made it, which selecting the tab always does.
    pub(super) fn render_notes(&self, _cx: &mut Context<Self>) -> AnyElement {
        match &self.notes {
            Some(page) => div()
                .id("orchestrator-notes")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_3()
                .child(page.clone())
                .into_any_element(),
            None => div().into_any_element(),
        }
    }
}
