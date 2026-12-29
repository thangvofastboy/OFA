//! The remote confirm switch: whether a paired phone or computer may confirm
//! on itself the destructive or outward actions it asks of this computer.
//! Turning it on asks here, and the confirmation is kept in the state file;
//! turning it off applies at once and clears it.
use super::super::{SettingsWindow, ui};
use crate::{
    i18n::tr,
    remote::{self, Settings},
};
use gpui::{prelude::*, *};

impl SettingsWindow {
    fn toggle_remote_confirm(&mut self, cx: &mut Context<Self>) {
        let Ok(saved) = &self.remote.saved else {
            return;
        };
        if saved.allow_remote_confirm {
            let next = Settings {
                allow_remote_confirm: false,
                ..saved.clone()
            };
            self.remote.remote_confirming = false;
            self.save_remote(next, cx);
        } else {
            self.remote.remote_confirming = true;
            cx.notify();
        }
    }

    fn confirm_remote_confirm(&mut self, cx: &mut Context<Self>) {
        self.remote.remote_confirming = false;
        let Ok(saved) = &self.remote.saved else {
            return;
        };
        let next = Settings {
            allow_remote_confirm: true,
            ..saved.clone()
        };
        remote::confirm_remote_confirm(next, cx);
        self.reload(cx);
    }

    pub(super) fn render_remote_confirm(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let saved = self.remote.saved.as_ref().ok();
        let on = saved.is_some_and(|saved| saved.allow_remote_confirm);
        // Without the secret the switch cannot hold: it is offered only with one.
        let secret = saved.is_some_and(|saved| saved.terminal_secret.is_set());
        let usable = saved.is_some() && (on || secret);
        let toggle = ui::toggle(theme, "settings-remote-confirm", on, usable)
            .when(usable, |toggle| {
                toggle.on_click(cx.listener(|this, _, _, cx| this.toggle_remote_confirm(cx)))
            });
        let description = if secret {
            tr(
                "A paired phone or computer may confirm on itself quitting OFA and detaching a window's host. It shows this computer's name and the exact action, sends the terminal secret key again, and the action runs only if nothing changed since.",
            )
        } else {
            tr("Needs terminal_secret in ofa-remote.toml first.")
        };
        let row = ui::row(
            theme,
            "remote-confirm",
            tr("Let paired devices confirm actions on themselves"),
        )
        .description(description)
        .control(toggle);
        div().child(row).when(self.remote.remote_confirming, |page| {
            page.child(
                ui::row(theme, "remote-confirm-ask", tr("Let paired devices confirm?"))
                    .description(tr(
                        "Anyone holding a paired, approved device and the terminal secret key could then quit OFA or detach a host without anyone at this computer. Nothing is confirmed from a device before someone logs in here.",
                    ))
                    .control(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                ui::button(theme, "remote-confirm-on-button", tr("Turn on"), true)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_remote_confirm(cx);
                                    })),
                            )
                            .child(
                                ui::button(theme, "remote-confirm-cancel-button", tr("Cancel"), true)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.remote.remote_confirming = false;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
        })
    }
}
