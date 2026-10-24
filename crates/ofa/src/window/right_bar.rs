//! The quick-access strip on the window's right edge, shown only when
//! `[right_bar] show` is on and never in zen mode. Each icon opens one
//! feature the user reaches often; its tooltip names it.
use super::HerdrWindow;
use super::claude_tab::ClaudeCommand;
use crate::{controls::Command, i18n::tr, orchestrator::Provider};
use gpui::{prelude::*, *};

/// Width of the strip, in logical pixels.
const WIDTH: f32 = 40.;
const ICON: f32 = 16.;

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

    /// The strip, or nothing while it is off or zen mode hides the chrome.
    pub(super) fn render_right_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.config.right_bar.show || self.zen_layout() {
            return None;
        }
        let theme = &self.theme;
        let button = |id: &'static str, icon: &'static str, label: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex()
                .items_center()
                .justify_center()
                .w(px(WIDTH))
                .h(px(WIDTH))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(theme.active)))
                .tooltip(self.hint(label))
                .child(
                    svg()
                        .path(icon)
                        .size(px(ICON))
                        .text_color(rgb(crate::icons::tint_for(icon, theme.foreground))),
                )
        };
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
                .child(
                    button(
                        "right-bar-project",
                        "icons/diff-split.svg",
                        tr("Project files"),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_files_tab(window, cx);
                    })),
                )
                .child(
                    button("right-bar-files", "icons/code.svg", tr("Go to file")).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.command(Command::GoToFile, window, cx);
                        }),
                    ),
                )
                .child(
                    button(
                        "right-bar-review",
                        "icons/diff-unified.svg",
                        tr("Review changes"),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_review(window, cx);
                    })),
                )
                .child(
                    button(
                        "right-bar-palette",
                        "icons/search.svg",
                        tr("Command palette"),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.command(Command::Palette, window, cx);
                    })),
                )
                .child(
                    button("right-bar-notes", "icons/file.svg", tr("Notes")).on_click(
                        cx.listener(|this, _, window, cx| this.open_notes_tab(window, cx)),
                    ),
                )
                .child(
                    button(
                        "right-bar-orchestrator",
                        "icons/sessions.svg",
                        tr("Orchestrator"),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_orchestrator_popup(window, cx);
                    })),
                )
                .child(
                    button("right-bar-linear", "icons/linear.svg", tr("Linear issues")).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.open_orchestrator_source(Provider::Linear, window, cx);
                        }),
                    ),
                )
                .child(
                    button("right-bar-companies", "icons/user.svg", tr("Companies")).on_click(
                        cx.listener(|this, _, window, cx| this.open_companies_tab(window, cx)),
                    ),
                )
                .child(
                    button(
                        "right-bar-profiles",
                        "icons/devices.svg",
                        tr("Claude profiles"),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_claude_profiles(window, cx);
                    })),
                )
                .child(
                    button("right-bar-e2e", "icons/pass.svg", tr("E2E dashboard"))
                        .on_click(|_, _, cx| cx.open_url("http://127.0.0.1:4477")),
                )
                .child(
                    button("right-bar-mods", "icons/plug.svg", tr("Claude mods")).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.open_claude_command(ClaudeCommand::Mods, cx);
                        }),
                    ),
                )
                .child(
                    button("right-bar-tutien", "icons/play.svg", tr("Tu Tien")).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.open_claude_command(ClaudeCommand::Tutien, cx);
                        }),
                    ),
                )
                .child(
                    button("right-bar-ssh", "icons/terminal.svg", tr("SSH hosts")).on_click(
                        cx.listener(|this, _, window, cx| this.open_hosts_tab(window, cx)),
                    ),
                )
                .child(
                    button("right-bar-settings", "icons/settings.svg", tr("Settings")).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.command(Command::Settings, window, cx);
                        }),
                    ),
                )
                .into_any_element(),
        )
    }
}
