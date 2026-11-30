//! The quick-access strip on the window's right edge, shown only when
//! `[right_bar] show` is on and never in zen mode. Each icon opens one
//! feature the user reaches often; its tooltip names it, and its own
//! `[right_bar]` key hides it.
use super::HerdrWindow;
use crate::{
    config::RightBarItem as Item,
    controls::Command,
    i18n::tr,
    orchestrator::{MAX_POPUP_WIDTH, OrchestratorView, Provider},
};
use gpui::{prelude::*, *};

/// Width of the strip, in logical pixels.
const WIDTH: f32 = 40.;
const ICON: f32 = 16.;

/// The share of the window an item's drawer takes, sized to what its page
/// shows: notes and the file tree are a column, while the orchestrator's
/// lists, companies and issues have details beside them. Items that open no
/// drawer have none.
pub(crate) fn drawer_width(item: Item) -> Option<f32> {
    match item {
        Item::Notes => Some(0.45),
        Item::Databases | Item::Kubernetes | Item::ArgoCd => Some(0.5),
        Item::Grafana => Some(0.6),
        Item::Project => Some(0.5),
        Item::Linear | Item::Orchestrator => Some(0.6),
        Item::Claude | Item::Cleanup => Some(0.45),
        Item::Companies => Some(MAX_POPUP_WIDTH),
        Item::E2e
        | Item::Files
        | Item::Palette
        | Item::Profiles
        | Item::Remote
        | Item::Review
        | Item::Settings
        | Item::Zen => None,
    }
}

impl HerdrWindow {
    /// Opens the usage panel on Claude, where the profile list and its switch
    /// are, beside the strip and rising from the status bar as the status
    /// bar's own panels do, so it gets the window's full height.
    fn open_claude_profiles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(provider) = crate::usage::find_provider("claude") else {
            return;
        };
        let bottom =
            window.viewport_size().height - px(self.status_bar_height() + crate::usage::PANEL_GAP);
        let anchor = point(
            window.mouse_position().x - px(crate::usage::PANEL_WIDTH),
            bottom,
        );
        self.open_usage(provider, anchor, window, cx);
    }

    /// Opens one of the orchestrator's pages in the drawer, as wide as it
    /// needs.
    fn open_drawer(
        &mut self,
        item: Item,
        window: &mut Window,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut OrchestratorView, &mut Context<OrchestratorView>),
    ) {
        let width = drawer_width(item).unwrap_or(MAX_POPUP_WIDTH);
        self.open_orchestrator_popup(width, window, cx, apply);
        // The popup may not have opened (Clean up busy, no workspace), and
        // opening one can close another workspace's, which clears the field.
        if self.orchestrator_popup.is_some() {
            self.drawer_item = Some(item);
        }
    }

    /// The item whose drawer is open, for the strip to mark.
    pub(super) fn active_item(&self) -> Option<Item> {
        if self.cleanup_drawer.is_some() {
            Some(Item::Cleanup)
        } else if self.claude_drawer.is_some() {
            Some(Item::Claude)
        } else if self
            .orchestrator_popup
            .is_some_and(|popup| self.orchestrators.contains_key(&popup.tab()))
        {
            self.drawer_item
        } else {
            None
        }
    }

    /// How much of the window's right edge the strip takes.
    pub(super) fn right_bar_width(&self) -> f32 {
        if self.config.right_bar.show && !self.zen_layout() {
            WIDTH
        } else {
            0.
        }
    }

    /// What clicking one icon of the strip does.
    pub(super) fn right_bar_click(
        &mut self,
        item: Item,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match item {
            Item::Project => self.open_drawer(item, window, cx, |view, cx| view.show_files(cx)),
            Item::Files => self.command(Command::GoToFile, window, cx),
            Item::Review => self.open_review(window, cx),
            Item::Palette => self.command(Command::Palette, window, cx),
            Item::Notes => self.open_drawer(item, window, cx, |view, cx| view.show_notes(cx)),
            Item::Databases => {
                self.open_drawer(item, window, cx, |view, cx| view.show_databases(cx))
            }
            Item::Kubernetes => {
                self.open_drawer(item, window, cx, |view, cx| view.show_kubernetes(cx))
            }
            Item::ArgoCd => self.open_drawer(item, window, cx, |view, cx| view.show_argocd(cx)),
            Item::Grafana => self.open_drawer(item, window, cx, |view, cx| view.show_grafana(cx)),
            Item::Orchestrator => self.open_drawer(item, window, cx, |_, _| {}),
            Item::Linear => self.open_drawer(item, window, cx, |view, cx| {
                view.show_source(Provider::Linear, cx);
            }),
            Item::Companies => {
                self.open_drawer(item, window, cx, |view, cx| view.show_companies(cx));
            }
            Item::Claude => self.toggle_claude_drawer(window, cx),
            Item::Cleanup => self.toggle_cleanup_drawer(window, cx),
            Item::Profiles => self.open_claude_profiles(window, cx),
            Item::E2e => cx.open_url("http://127.0.0.1:4477"),
            Item::Remote => {
                crate::remote::open_panel(self.theme.clone(), self.config.ui.clone(), cx)
            }
            // The strip hides in zen mode, so this only ever enters it.
            Item::Zen => self.command(Command::ToggleZenMode, window, cx),
            Item::Settings => self.command(Command::Settings, window, cx),
        }
    }

    /// The strip, or nothing while it is off or zen mode hides the chrome.
    pub(super) fn render_right_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bar = &self.config.right_bar;
        if self.right_bar_width() == 0. {
            return None;
        }
        let theme = &self.theme;
        let active_item = self.active_item();
        let buttons = Item::ALL
            .iter()
            .filter(|&&item| bar.shows(item))
            .map(|&item| {
                let (id, icon) = (item.id(), item.icon());
                let active = active_item == Some(item);
                let wash = theme.primary_wash();
                div()
                    .id(id)
                    .debug_selector(move || id.into())
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(WIDTH))
                    .h(px(WIDTH))
                    .cursor_pointer()
                    .when(active, |button| button.bg(rgb(wash)))
                    .when(!active, |button| {
                        button.hover(|style| style.bg(rgb(theme.active)))
                    })
                    .tooltip(self.hint(tr(item.label())))
                    .when(active, |button| {
                        button.child(
                            div()
                                .debug_selector(|| "right-bar-active".into())
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left_0()
                                .w(px(2.))
                                .bg(rgb(theme.primary())),
                        )
                    })
                    .child(svg().path(icon).size(px(ICON)).text_color(rgb(if active {
                        crate::icons::tint_for(icon, theme.text_on(wash))
                    } else {
                        crate::icons::tint_for(icon, theme.foreground)
                    })))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.right_bar_click(item, window, cx);
                    }))
            });
        Some(
            div()
                .id("right-bar")
                .debug_selector(|| "right-bar".into())
                .flex()
                .flex_col()
                .flex_none()
                .w(px(WIDTH))
                .h_full()
                // A short window scrolls the strip instead of clipping its last icons.
                .overflow_y_scroll()
                .py_1()
                .border_l_1()
                .border_color(rgb(theme.active))
                .children(buttons)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests;
