//! Tabs & panes: tab bar, closing confirmations, pane focus and session restore.
use super::{SettingsWindow, on_value, ui};
use crate::{
    config::preferences::Preference,
    herdr_settings::{Edit, TabBarPosition},
    i18n::{tr, trf, trk},
    settings_window::remote_history::HostState,
};
use gpui::{prelude::*, *};

impl SettingsWindow {
    pub(in crate::settings_window) fn render_tabs(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let ready = self.controls_shared_ready();
        let shared = self.shared.as_ref();
        let position = shared.map(|shared| shared.tab_bar_position);
        let hide = shared.is_some_and(|shared| shared.hide_tab_bar_when_single_tab);
        let history = shared.is_some_and(|shared| shared.pane_history);
        let mut page = div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Tab bar"), Some(ui::Source::Shared)))
            .child(
                self.gate_shared(ui::row(theme, "tabs-position", tr("Position")))
                    .control(ui::segmented(
                        theme,
                        "tabs-position-control",
                        &[
                            (TabBarPosition::Top, tr("Top")),
                            (TabBarPosition::Bottom, tr("Bottom")),
                        ],
                        position,
                        ready,
                        on_value(cx, |this, choice, _, cx| {
                            this.save_shared(Edit::TabBarPosition(choice), cx)
                        }),
                    )),
            )
            .child(
                self.gate_shared(ui::row(
                    theme,
                    "tabs-hide-single",
                    tr("Hide with a single tab"),
                ))
                .control(
                    ui::toggle(theme, "tabs-hide-single-toggle", hide, ready).when(
                        ready,
                        |toggle| {
                            toggle.on_click(cx.listener(move |this, _, _, cx| {
                                this.save_shared(Edit::HideSingleTabBar(!hide), cx)
                            }))
                        },
                    ),
                ),
            )
            .child(ui::section(theme, trk("Closing"), None))
            .child(
                ui::row(
                    theme,
                    "tabs-confirm-tab",
                    tr("Confirm before closing a tab"),
                )
                .control(self.preference_toggle(
                    "tabs-confirm-tab-toggle",
                    self.config.confirm_close_tab,
                    Preference::ConfirmCloseTab(!self.config.confirm_close_tab),
                    cx,
                )),
            )
            .child(
                ui::row(
                    theme,
                    "tabs-confirm-pane",
                    tr("Confirm before closing a pane"),
                )
                .control(self.preference_toggle(
                    "tabs-confirm-pane-toggle",
                    self.config.confirm_close_pane,
                    Preference::ConfirmClosePane(!self.config.confirm_close_pane),
                    cx,
                )),
            )
            .child(
                ui::row(theme, "tabs-dim-unfocused", tr("Dim unfocused panes"))
                    .description(tr(
                        "Fade every pane but the one in focus when a tab is split.",
                    ))
                    .control(self.preference_toggle(
                        "tabs-dim-unfocused-toggle",
                        self.config.panes.dim_unfocused,
                        Preference::DimUnfocusedPanes(!self.config.panes.dim_unfocused),
                        cx,
                    )),
            )
            .child(
                ui::row(theme, "tabs-focus-ring", tr("Ring the focused pane"))
                    .description(tr(
                        "Draw the accent colour around the pane in focus when a tab is split.",
                    ))
                    .control(self.preference_toggle(
                        "tabs-focus-ring-toggle",
                        self.config.panes.focus_ring,
                        Preference::FocusRing(!self.config.panes.focus_ring),
                        cx,
                    )),
            )
            .child(
                ui::row(
                    theme,
                    "tabs-confirm-workspace",
                    tr("Confirm before closing a workspace"),
                )
                .control(self.preference_toggle(
                    "tabs-confirm-workspace-toggle",
                    self.config.confirm_close_workspace,
                    Preference::ConfirmCloseWorkspace(!self.config.confirm_close_workspace),
                    cx,
                )),
            )
            .child(ui::section(theme, trk("Panes"), None))
            .child(self.gate_shared(self.default_shell_row(cx)))
            .children(self.pane_key_rows(cx))
            .child(
                ui::row(theme, "tabs-focus-follows-mouse", tr("Focus follows mouse"))
                    .description(tr(
                        "The pointer chooses the active pane within a split terminal tab.",
                    ))
                    .control(self.preference_toggle(
                        "tabs-focus-follows-mouse-toggle",
                        self.config.focus_follows_mouse,
                        Preference::FocusFollowsMouse(!self.config.focus_follows_mouse),
                        cx,
                    )),
            )
            .child(ui::section(theme, trk("Zen mode"), None))
            .child(
                ui::row(theme, "tabs-zen-fullscreen", tr("Full screen in zen mode"))
                    .description(tr(
                        "Zen mode also enters full screen, and leaves it again on the way out.",
                    ))
                    .control(self.preference_toggle(
                        "tabs-zen-fullscreen-toggle",
                        self.config.zen.fullscreen,
                        Preference::ZenFullscreen(!self.config.zen.fullscreen),
                        cx,
                    )),
            )
            .children(self.zen_number_rows(cx))
            .child(ui::section(theme, trk("Session restore"), None))
            .child(
                self.gate_shared(
                    ui::row(
                        theme,
                        "tabs-pane-history",
                        tr("Restore scrollback after Herdr restarts"),
                    )
                    .tag(ui::Source::Shared)
                    .description(tr(
                        "Experimental. Herdr saves pane output to session-history.json and \
                         replays it when the daemon restarts.",
                    )),
                )
                .control(
                    ui::toggle(theme, "tabs-pane-history-toggle", history, ready).when(
                        ready,
                        |toggle| {
                            toggle.on_click(cx.listener(move |this, _, _, cx| {
                                this.save_shared(Edit::PaneHistory(!history), cx)
                            }))
                        },
                    ),
                ),
            );
        let open = !self.quitting && self.closing.is_none();
        for (index, host) in self.remote_history.hosts().iter().enumerate() {
            let (checked, settled) = match &host.state {
                HostState::Ready(history) => (history.enabled, true),
                HostState::Saving(history) => (history.enabled, false),
                HostState::Loading | HostState::Failed(_) => (false, false),
            };
            let enabled = open && settled;
            let target = host.target.clone();
            let note = match &host.state {
                HostState::Loading => tr("Reading host config\u{2026}").to_owned(),
                HostState::Saving(_) => tr("Saving host config\u{2026}").to_owned(),
                HostState::Failed(error) => trf("{}. Reload configuration to try again.", &[error]),
                HostState::Ready(_) => tr("Each SSH host keeps its own setting.").to_owned(),
            };
            let id = format!("tabs-pane-history-host-{index}");
            page = page.child(
                ui::row(theme, id.clone(), host.label.clone())
                    .description(note)
                    .control(
                        ui::toggle(theme, format!("{id}-toggle"), checked, enabled).when(
                            enabled,
                            |toggle| {
                                toggle.on_click(cx.listener(move |this, _, _, cx| {
                                    this.save_remote_history(&target, !checked, cx);
                                }))
                            },
                        ),
                    ),
            );
        }
        page
    }
}
