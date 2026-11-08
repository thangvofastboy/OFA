//! Status bar: a switch per item, and how compactly a shown item draws.
//! Usage and CPU/memory keep their existing visibility keys,
//! which also stop their sampling.
use super::text_fields::TextKey;
use super::{SettingsWindow, on_value, ui};
use crate::config::{
    Config,
    preferences::Preference,
    status_bar::{Button, Detail, Edit},
};
use crate::i18n::{tr, trk};
use gpui::{prelude::*, *};

/// Minutes between reads of the services' usage, as the segmented strip offers them.
const REFRESH_CHOICES: [(u16, &str); 6] = [
    (1, trk("1 min")),
    (5, trk("5 min")),
    (10, trk("10 min")),
    (15, trk("15 min")),
    (30, trk("30 min")),
    (60, trk("1 hour")),
];

const DETAILS: [(Detail, &str); 2] = [
    (Detail::Detailed, trk("Detailed")),
    (Detail::Compact, trk("Compact")),
];
const STYLES: [(Button, &str); 2] = [
    (Button::Label, trk("With label")),
    (Button::Icon, trk("Icon only")),
];

/// A status bar button row: its id, title, current value and edit.
struct ButtonRow {
    id: &'static str,
    toggle: &'static str,
    style: &'static str,
    title: &'static str,
    current: Button,
    edit: fn(Button) -> Edit,
}

impl SettingsWindow {
    pub(in crate::settings_window) fn render_status_bar(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let items = self.config.status_bar;
        let usage = self.config.usage.show;
        let system_load = self.config.show_system_load;
        let keep_awake = items.keep_awake;
        let credits = items.usage_credits;
        let buttons = [
            ButtonRow {
                id: "status-processes",
                toggle: "status-processes-toggle",
                style: "status-processes-style",
                title: trk("App Processes"),
                current: items.processes,
                edit: Edit::Processes,
            },
            ButtonRow {
                id: "status-theme",
                toggle: "status-theme-toggle",
                style: "status-theme-style",
                title: trk("Theme"),
                current: items.theme,
                edit: Edit::Theme,
            },
            ButtonRow {
                id: "status-shortcuts",
                toggle: "status-shortcuts-toggle",
                style: "status-shortcuts-style",
                title: trk("Shortcuts"),
                current: items.shortcuts,
                edit: Edit::Shortcuts,
            },
            ButtonRow {
                id: "status-report-issue",
                toggle: "status-report-issue-toggle",
                style: "status-report-issue-style",
                title: trk("Report issue"),
                current: items.report_issue,
                edit: Edit::ReportIssue,
            },
        ];
        div()
            .flex()
            .flex_col()
            .child(
                ui::row(theme, "status-show", tr("Show the status bar"))
                    .description(tr(
                        "View > Toggle Status Bar still hides it for the session.",
                    ))
                    .control(self.preference_toggle(
                        "status-show-toggle",
                        items.show,
                        Preference::StatusBar(Edit::Show(!items.show)),
                        cx,
                    )),
            )
            .child(ui::section(theme, trk("Items"), Some(ui::Source::Local)))
            .child(
                ui::row(theme, "status-usage", tr("Usage"))
                    .description(tr(
                        "Plan usage for signed-in AI services. Compact shows each service's \
                         tightest limit as one share; Detailed adds a meter and its two \
                         tightest windows.",
                    ))
                    .control(self.detail_control(
                        "status-usage-detail",
                        items.usage,
                        usage,
                        Edit::Usage,
                        cx,
                    ))
                    .control(
                        ui::toggle(theme, "status-usage-toggle", usage, true).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.save_native(move || Config::save_usage_visibility(!usage), cx);
                            }),
                        ),
                    ),
            )
            .child(
                ui::row(theme, "status-system-load", tr("CPU and memory"))
                    .description(tr(
                        "Hiding CPU and memory also removes them from sidebar host rows.",
                    ))
                    .control(self.detail_control(
                        "status-system-load-detail",
                        items.system_load,
                        system_load,
                        Edit::SystemLoad,
                        cx,
                    ))
                    .control(self.preference_toggle(
                        "status-system-load-toggle",
                        system_load,
                        Preference::ShowSystemLoad(!system_load),
                        cx,
                    )),
            )
            .child(
                ui::row(theme, "status-keep-awake", tr("Keep display awake")).control(
                    self.preference_toggle(
                        "status-keep-awake-toggle",
                        keep_awake,
                        Preference::StatusBar(Edit::KeepAwake(!keep_awake)),
                        cx,
                    ),
                ),
            )
            .child(
                ui::row(theme, "status-usage-credits", tr("Show credits")).control(
                    self.preference_toggle(
                        "status-usage-credits-toggle",
                        credits,
                        Preference::StatusBar(Edit::UsageCredits(!credits)),
                        cx,
                    ),
                ),
            )
            .child(
                ui::row(theme, "status-usage-topbar", tr("Usage in the title bar"))
                    .description(tr("Plan usage beside the tabs in the window's title bar."))
                    .control(self.preference_toggle(
                        "status-usage-topbar-toggle",
                        self.config.usage.topbar,
                        Preference::UsageTopbar(!self.config.usage.topbar),
                        cx,
                    )),
            )
            .child(
                ui::row(theme, "status-usage-detected", tr("Every detected agent"))
                    .description(tr(
                        "A tab for each installed agent, saying why when it is not signed in.",
                    ))
                    .control(self.preference_toggle(
                        "status-usage-detected-toggle",
                        self.config.usage.show_detected,
                        Preference::UsageShowDetected(!self.config.usage.show_detected),
                        cx,
                    )),
            )
            .child(self.text_row(
                TextKey::ShowProviders,
                "status-usage-show-providers",
                tr("Always show providers"),
                tr("Provider ids shown even without a sign-in here, comma separated."),
                tr("Use provider ids this build knows, such as claude or codex."),
                cx,
            ))
            .child(self.text_row(
                TextKey::HideProviders,
                "status-usage-hide-providers",
                tr("Never show providers"),
                tr("Provider ids hidden even when detected, comma separated."),
                tr("Use provider ids this build knows, such as claude or codex."),
                cx,
            ))
            .child(
                ui::row(theme, "status-usage-refresh", tr("Check usage every"))
                    .description(tr(
                        "How often the services' usage is read again. The services limit how \
                         often they answer, so shorter is not always better.",
                    ))
                    .control(ui::segmented(
                        theme,
                        "status-usage-refresh-choice",
                        &REFRESH_CHOICES.map(|(minutes, label)| (minutes, tr(label))),
                        // A value typed in the file between the choices lights none.
                        Some(self.config.usage.refresh_minutes),
                        true,
                        on_value(cx, |this, minutes: u16, _, cx| {
                            this.save_preference(Preference::UsageRefreshMinutes(minutes), cx)
                        }),
                    )),
            )
            .children(cfg!(target_os = "macos").then(|| {
                ui::row(theme, "status-usage-cookies", tr("Read browser sign-ins"))
                    .description(tr(
                        "Providers you always show may read their web sign-in from Chrome or Safari.",
                    ))
                    .control(self.preference_toggle(
                        "status-usage-cookies-toggle",
                        self.config.usage.browser_cookies,
                        Preference::UsageBrowserCookies(!self.config.usage.browser_cookies),
                        cx,
                    ))
            }))
            .children(buttons.map(|button| self.button_row(button, cx)))
            .child(ui::section(theme, trk("Order"), Some(ui::Source::Local)))
            .children(self.order_rows(cx))
            .child(
                self.control_note(tr(
                    "Listening ports are under General. The version stays, since it says when \
                     an update is ready.",
                ))
                .mt(px(10.))
                .text_size(rems(11. / 16.)),
            )
    }

    /// Detailed or Compact for an item; inert while the item is hidden.
    fn detail_control(
        &self,
        id: &'static str,
        current: Detail,
        shown: bool,
        edit: fn(Detail) -> Edit,
        cx: &mut Context<Self>,
    ) -> Div {
        ui::segmented(
            &self.theme,
            id,
            &DETAILS.map(|(detail, label)| (detail, tr(label))),
            shown.then_some(current),
            shown,
            on_value(cx, move |this, detail, _, cx| {
                this.save_preference(Preference::StatusBar(edit(detail)), cx)
            }),
        )
    }

    /// The buttons at the bar's right end, left to right, each with arrows
    /// that move it one place.
    fn order_rows(&self, cx: &mut Context<Self>) -> Vec<ui::Row> {
        let order = self.config.status_bar.order;
        let last = order.0.len() - 1;
        order
            .0
            .iter()
            .enumerate()
            .map(|(at, &slot)| {
                let arrow = |earlier: bool| {
                    let (icon, name) = if earlier {
                        ("icons/chevron-up.svg", "up")
                    } else {
                        ("icons/chevron-down.svg", "down")
                    };
                    let live = if earlier { at > 0 } else { at < last };
                    let id = format!("status-order-{}-{name}", slot.key());
                    div()
                        .id(SharedString::from(id.clone()))
                        .debug_selector(move || id.clone())
                        .size(px(24.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(crate::config::corners::small()))
                        .when(!live, |arrow| arrow.opacity(0.35))
                        .when(live, |arrow| {
                            arrow
                                .cursor_pointer()
                                .hover(|arrow| arrow.bg(rgb(self.theme.active)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let moved = order.moved(slot, earlier);
                                    this.save_preference(
                                        Preference::StatusBar(Edit::Order(moved)),
                                        cx,
                                    );
                                }))
                        })
                        .child(
                            svg()
                                .path(icon)
                                .size(px(12.))
                                .text_color(rgb(crate::icons::tint_for(icon, self.theme.muted))),
                        )
                };
                ui::row(
                    &self.theme,
                    format!("status-order-{}", slot.key()),
                    tr(slot.label()),
                )
                .control(
                    div()
                        .flex()
                        .gap(px(4.))
                        .child(arrow(true))
                        .child(arrow(false)),
                )
            })
            .collect()
    }

    /// A switch that hides the button, then whether it keeps its name.
    fn button_row(&self, button: ButtonRow, cx: &mut Context<Self>) -> ui::Row {
        let ButtonRow {
            id,
            toggle,
            style,
            title,
            current,
            edit,
        } = button;
        let shown = current.shown();
        let toggled = if shown { Button::Hidden } else { Button::Label };
        ui::row(&self.theme, id, tr(title))
            .control(ui::segmented(
                &self.theme,
                style,
                &STYLES.map(|(style, label)| (style, tr(label))),
                shown.then_some(current),
                shown,
                on_value(cx, move |this, choice, _, cx| {
                    this.save_preference(Preference::StatusBar(edit(choice)), cx)
                }),
            ))
            .control(self.preference_toggle(
                toggle,
                shown,
                Preference::StatusBar(edit(toggled)),
                cx,
            ))
    }
}

#[cfg(test)]
mod tests;
