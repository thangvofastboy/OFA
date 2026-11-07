//! Linear: the API key the orchestrator reads, saved in the system keyring.
//! The key is pasted from the clipboard, never typed into a text field, so it
//! is never drawn on screen. Saving and clearing block on the keyring, so they
//! run through `save_native` on a worker.
use super::super::{SettingsWindow, ui};
use crate::i18n::tr;
use crate::linear_key::{self, Status};
use crate::settings_window::pages::text_fields::TextKey;
use gpui::{prelude::*, *};

impl SettingsWindow {
    pub(in crate::settings_window) fn render_linear(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let (state, detail) = match &self.linear_key {
            Status::FromEnvironment => (
                tr("Set by LINEAR_API_KEY"),
                tr("The environment variable wins over a saved key."),
            ),
            Status::Saved => (
                tr("Saved in the system keyring"),
                tr("Used for Linear issues."),
            ),
            Status::Missing => (
                tr("Not set"),
                tr("Copy the key from Linear, then paste it here."),
            ),
            Status::Unavailable(_) => (
                tr("The system keyring is unavailable"),
                tr("Set LINEAR_API_KEY instead."),
            ),
        };
        let can_save = !matches!(
            self.linear_key,
            Status::Unavailable(_) | Status::FromEnvironment
        );
        let can_clear = matches!(self.linear_key, Status::Saved);
        div()
            .flex()
            .flex_col()
            .child(ui::section(theme, tr("API key"), None))
            .child(
                ui::row(theme, "linear-key-status", state)
                    .description(detail)
                    .control(
                        ui::button(theme, "linear-key-paste", tr("Paste key"), can_save).when(
                            can_save,
                            |button| {
                                button.on_click(cx.listener(|this, _, _, cx| {
                                    let Some(text) =
                                        cx.read_from_clipboard().and_then(|item| item.text())
                                    else {
                                        return;
                                    };
                                    let key = text.trim().to_owned();
                                    this.save_native(move || Ok(linear_key::save(&key)?), cx);
                                }))
                            },
                        ),
                    ),
            )
            .child(
                ui::row(theme, "linear-key-clear", tr("Remove saved key"))
                    .description(tr(
                        "Removes the key from the keyring. LINEAR_API_KEY is not changed.",
                    ))
                    .control(
                        ui::danger_button(theme, "linear-key-clear-button", tr("Remove"), can_clear).when(
                            can_clear,
                            |button| {
                                button.on_click(cx.listener(|this, _, _, cx| {
                                    this.save_native(|| Ok(linear_key::clear()?), cx);
                                }))
                            },
                        ),
                    ),
            )
            .child(ui::section(theme, tr("Issue list"), None))
            .child(self.text_row(
                TextKey::LinearAssignees,
                "linear-assignees",
                tr("Assigned to"),
                tr("Emails of the people whose issues the Linear tab lists, comma separated. Empty lists everyone's."),
                tr("Use email addresses such as ada@example.com, at most 20."),
                cx,
            ))
            .child(self.text_row(
                TextKey::LinearStatuses,
                "linear-statuses",
                tr("Statuses"),
                tr("Workflow state names to list, comma separated. Empty lists every status."),
                tr("Use state names exactly as Linear shows them, at most 20."),
                cx,
            ))
            .child(self.render_grafana(cx))
    }

    /// Grafana: the service-account token the Grafana tab reads with, saved in
    /// the keyring like the Linear key. The server address is `[grafana] url`
    /// in the config file, shown here so it is not guessed.
    fn render_grafana(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let (state, detail) = match &self.grafana_token {
            crate::grafana::TokenStatus::FromEnvironment => (
                tr("Set by GRAFANA_TOKEN"),
                tr("The environment variable wins over a saved token."),
            ),
            crate::grafana::TokenStatus::Saved => (
                tr("Saved in the system keyring"),
                tr("Used for the Grafana tab."),
            ),
            crate::grafana::TokenStatus::Missing => (
                tr("Not set"),
                tr("Create a service-account token in Grafana, copy it, then paste it here."),
            ),
            crate::grafana::TokenStatus::Unavailable(_) => (
                tr("The system keyring is unavailable"),
                tr("Set GRAFANA_TOKEN instead."),
            ),
        };
        let can_save = !matches!(
            self.grafana_token,
            crate::grafana::TokenStatus::Unavailable(_)
                | crate::grafana::TokenStatus::FromEnvironment
        );
        let can_clear = matches!(self.grafana_token, crate::grafana::TokenStatus::Saved);
        let url = if self.config.grafana.url.is_empty() {
            tr("Not set. Add [grafana] url = \"https://…\" to the config file.")
        } else {
            self.config.grafana.url.as_str()
        };
        div()
            .flex()
            .flex_col()
            .child(ui::section(theme, tr("Grafana"), None))
            .child(
                ui::row(theme, "linear-grafana-url", tr("Server"))
                    .description(tr(
                        "Set in the config file under [grafana] url; https, or http for localhost.",
                    ))
                    .control(div().text_color(rgb(theme.muted)).child(url.to_owned())),
            )
            .child(
                ui::row(theme, "linear-grafana-token-status", state)
                    .description(detail)
                    .control(
                        ui::button(theme, "grafana-token-paste", tr("Paste token"), can_save).when(
                            can_save,
                            |button| {
                                button.on_click(cx.listener(|this, _, _, cx| {
                                    let Some(text) =
                                        cx.read_from_clipboard().and_then(|item| item.text())
                                    else {
                                        return;
                                    };
                                    let token = text.trim().to_owned();
                                    this.save_native(move || Ok(crate::grafana::save(&token)?), cx);
                                }))
                            },
                        ),
                    ),
            )
            .child(
                ui::row(
                    theme,
                    "linear-grafana-token-clear",
                    tr("Remove saved token"),
                )
                .description(tr(
                    "Removes the token from the keyring. GRAFANA_TOKEN is not changed.",
                ))
                .control(
                    ui::danger_button(theme, "grafana-token-clear-button", tr("Remove"), can_clear)
                        .when(can_clear, |button| {
                            button.on_click(cx.listener(|this, _, _, cx| {
                                this.save_native(|| Ok(crate::grafana::clear()?), cx);
                            }))
                        }),
                ),
            )
    }
}
