//! The Companies tab: the companies agents work for, their roles, budgets,
//! and permission levels, managed in the same page Settings used to hold.
//! The page is made once and kept, so its selection and open choices survive
//! switching tabs.

use super::OrchestratorView;
use crate::settings_window::pages::CompaniesPage;
use gpui::{prelude::*, *};

impl OrchestratorView {
    /// Makes the page on first use and gives it the view's current look.
    pub(super) fn ensure_companies(&mut self, cx: &mut Context<Self>) {
        let (theme, font) = (self.look.theme.clone(), self.look.ui.clone());
        match &self.companies {
            Some(page) => page.update(cx, |page, _| page.set_look(&theme, &font)),
            None => {
                self.companies = Some(cx.new(|_| CompaniesPage::new(theme, font)));
            }
        }
    }

    /// The page, scrolled inside the tab. Drawn only after `ensure_companies`
    /// has made it, which selecting the tab always does.
    pub(super) fn render_companies(&self, _cx: &mut Context<Self>) -> AnyElement {
        match &self.companies {
            Some(page) => div()
                .id("orchestrator-companies")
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
