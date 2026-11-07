//! The Databases tab: the saved connections in the page
//! `settings_window::pages::DatabasesPage` draws. The page is made once and
//! kept; showing the tab reads the list again, as a hand edit or another
//! window may have changed it. What the page asks for (open a connection, run
//! or edit a file) goes on to the window as this view's own events.

use super::{Event, OrchestratorView};
use crate::settings_window::pages::{DatabasesEvent, DatabasesPage};
use gpui::{prelude::*, *};

impl OrchestratorView {
    /// Makes the page on first use, gives it the view's current look, and
    /// refreshes its list.
    pub(super) fn ensure_databases(&mut self, cx: &mut Context<Self>) {
        let (theme, font) = (self.look.theme.clone(), self.look.ui.clone());
        if let Some((page, _)) = &self.databases {
            return page.update(cx, |page, cx| {
                page.set_look(&theme, &font);
                page.reload(cx);
            });
        }
        let page = cx.new(|cx| DatabasesPage::new(theme, font, cx));
        let events = cx.subscribe(&page, |_, _, event: &DatabasesEvent, cx| {
            cx.emit(match event.clone() {
                DatabasesEvent::Open { connection, file } => {
                    Event::OpenDatabase { connection, file }
                }
                DatabasesEvent::Edit(path) => Event::OpenFile { path },
            });
        });
        self.databases = Some((page, events));
    }

    /// The page, scrolled inside the tab. Drawn only after `ensure_databases`
    /// has made it, which selecting the tab always does.
    pub(super) fn render_databases(&self, _cx: &mut Context<Self>) -> AnyElement {
        match &self.databases {
            Some((page, _)) => div()
                .id("orchestrator-databases")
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
