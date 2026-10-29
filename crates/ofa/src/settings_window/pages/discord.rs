//! Discord: the bot token in the system keyring, whether the link runs, and
//! the users whose messages are typed into an agent. The token and user IDs
//! are pasted from the clipboard, never typed into a field, so the token is
//! never drawn. Every save blocks on the keyring or the settings file, so it
//! runs through `save_native` on a worker.
use super::super::{SettingsWindow, ui};
use crate::{
    discord::{self, Token},
    i18n::{tr, trk},
};
use gpui::{prelude::*, *};

impl SettingsWindow {
    pub(in crate::settings_window) fn render_discord(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let report = &self.discord;
        let ready = report.problem.is_none();
        let (state, detail) = match report.token {
            Token::Saved => (
                tr("Saved in the system keyring"),
                tr("Used by the Discord link."),
            ),
            Token::Missing => (
                tr("Not set"),
                tr("Copy the bot token from the Discord developer portal, then paste it here."),
            ),
            Token::Unavailable => (
                tr("The system keyring is unavailable"),
                tr("On this system the token cannot be saved."),
            ),
        };
        let can_save = ready && report.token != Token::Unavailable;
        let can_clear = report.token == Token::Saved;
        let enabled = report.settings.enabled;
        let mut page = div()
            .flex()
            .flex_col()
            .child(self.control_note(tr(
                "Restart OFA to apply. The bot needs the Message Content intent, turned on in the Discord developer portal.",
            )))
            .children(report.problem.clone().map(|problem| self.control_note(problem)))
            .child(ui::section(theme, trk("Discord"), None))
            .child(
                ui::row(theme, "discord-enabled", tr("Enabled"))
                    .description(tr("Connect the bot when OFA starts."))
                    .control(
                        ui::toggle(theme, "discord-enabled-toggle", enabled, ready).when(
                            ready,
                            |toggle| {
                                toggle.on_click(cx.listener(move |this, _, _, cx| {
                                    this.save_native(
                                        move || {
                                            Ok(discord::update_settings(|settings| {
                                                settings.enabled = !enabled;
                                                Ok(())
                                            })?)
                                        },
                                        cx,
                                    );
                                }))
                            },
                        ),
                    ),
            )
            .child(
                ui::row(theme, "discord-token-status", state)
                    .description(detail)
                    .control(
                        ui::button(theme, "discord-token-paste", tr("Paste token"), can_save).when(
                            can_save,
                            |button| {
                                button.on_click(cx.listener(|this, _, _, cx| {
                                    let Some(text) =
                                        cx.read_from_clipboard().and_then(|item| item.text())
                                    else {
                                        return;
                                    };
                                    let token = text.trim().to_owned();
                                    this.save_native(move || Ok(discord::save_token(&token)?), cx);
                                }))
                            },
                        ),
                    ),
            )
            .child(
                ui::row(theme, "discord-token-clear", tr("Remove saved token"))
                    .description(tr("Removes the token from the keyring."))
                    .control(
                        ui::danger_button(theme, "discord-token-clear-button", tr("Remove"), can_clear)
                            .when(can_clear, |button| {
                                button.on_click(cx.listener(|this, _, _, cx| {
                                    this.save_native(|| Ok(discord::clear_token()?), cx);
                                }))
                            }),
                    ),
            )
            .child(ui::section(theme, trk("Allowed users"), None))
            .child(
                ui::row(theme, "discord-users", tr("Add a user"))
                    .description(tr(
                        "Only these Discord users can type into an agent. With nobody listed the bot obeys no one. Copy a user ID with Developer Mode on, then add it.",
                    ))
                    .control(
                        ui::button(theme, "discord-user-add", tr("Add from clipboard"), ready)
                            .when(ready, |button| {
                                button.on_click(cx.listener(|this, _, _, cx| {
                                    let Some(text) =
                                        cx.read_from_clipboard().and_then(|item| item.text())
                                    else {
                                        return;
                                    };
                                    let id = text.trim().to_owned();
                                    this.save_native(
                                        move || {
                                            Ok(discord::update_settings(|settings| {
                                                settings.allow(&id)
                                            })?)
                                        },
                                        cx,
                                    );
                                }))
                            }),
                    ),
            );
        for (index, user) in report.settings.allowed_users.iter().enumerate() {
            let id = user.clone();
            page = page.child(
                ui::row(theme, format!("discord-user-{index}"), user.clone()).control(
                    ui::danger_button(
                        theme,
                        format!("discord-user-remove-{index}"),
                        tr("Remove"),
                        ready,
                    )
                    .when(ready, |button| {
                        button.on_click(cx.listener(move |this, _, _, cx| {
                            let id = id.clone();
                            this.save_native(
                                move || {
                                    Ok(discord::update_settings(|settings| {
                                        settings.disallow(&id);
                                        Ok(())
                                    })?)
                                },
                                cx,
                            );
                        }))
                    }),
                ),
            );
        }
        page
    }
}
