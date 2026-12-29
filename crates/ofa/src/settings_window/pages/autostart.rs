//! Start at boot (Linux), on the Remote control page: the `ofa --headless`
//! user service. Turning it on, turning it off and stopping it now each go
//! through a confirm row here; `ofa autostart enable|disable` only opens it.
#[cfg(target_os = "linux")]
pub(crate) use linux::*;

#[cfg(not(target_os = "linux"))]
#[derive(Default)]
pub(in crate::settings_window) struct AutostartPage;

#[cfg(not(target_os = "linux"))]
impl super::super::SettingsWindow {
    pub(in crate::settings_window) fn render_autostart(
        &self,
        _: &mut gpui::Context<Self>,
    ) -> Option<gpui::Div> {
        None
    }

    pub(in crate::settings_window) fn refresh_autostart(&mut self, _: &mut gpui::Context<Self>) {}
}

#[cfg(target_os = "linux")]
mod linux {
    use super::super::super::{SettingsWindow, ui};
    use crate::{
        autostart::{self, Status, Unit},
        i18n::{tr, trf, trk},
    };
    use gpui::{prelude::*, *};

    /// Which confirm row shows.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum Ask {
        Disable,
        Enable,
        StopNow,
    }

    #[derive(Default)]
    pub(in crate::settings_window) struct AutostartPage {
        asking: Option<Ask>,
        /// The Enable confirm's switch: remote control before login.
        before_login: bool,
        busy: bool,
        failed: Option<String>,
        status: Option<Status>,
    }

    impl SettingsWindow {
        /// Reads the service off the UI thread.
        pub(in crate::settings_window) fn refresh_autostart(&mut self, cx: &mut Context<Self>) {
            let dir = crate::preferences::state_dir();
            let read = cx
                .background_executor()
                .spawn(async move { autostart::status(dir.as_deref()) });
            cx.spawn(async move |this, cx| {
                let status = read.await;
                let _ = this.update(cx, |this, cx| {
                    this.autostart.status = Some(status);
                    cx.notify();
                });
            })
            .detach();
        }

        /// Shows `ask`'s confirm, as `ofa autostart` does.
        pub(in crate::settings_window) fn ask_autostart(
            &mut self,
            ask: Ask,
            cx: &mut Context<Self>,
        ) {
            self.autostart.asking = Some(ask);
            self.autostart.before_login = true;
            self.autostart.failed = None;
            cx.notify();
        }

        fn run_autostart(&mut self, ask: Ask, cx: &mut Context<Self>) {
            let Some(dir) = crate::preferences::state_dir() else {
                self.autostart.failed =
                    Some(tr("OFA has no state folder to keep the confirmation in.").to_owned());
                cx.notify();
                return;
            };
            self.autostart.asking = None;
            self.autostart.busy = true;
            let before_login = self.autostart.before_login;
            let run = cx.background_executor().spawn(async move {
                match ask {
                    Ask::Disable => autostart::disable(&dir),
                    Ask::Enable => autostart::enable(&dir, before_login),
                    Ask::StopNow => autostart::stop_now(),
                }
            });
            cx.spawn(async move |this, cx| {
                let result = run.await;
                let _ = this.update(cx, |this, cx| {
                    this.autostart.busy = false;
                    this.autostart.failed = result.err().map(|error| {
                        tracing::warn!(%error, ?ask, "Start at boot did not change");
                        trf("Could not change start at boot: {}", &[&error])
                    });
                    this.refresh_autostart(cx);
                });
            })
            .detach();
        }

        /// Turning remote control before login off applies at once; on asks again.
        fn before_login_off(&mut self, cx: &mut Context<Self>) {
            let Some(dir) = crate::preferences::state_dir() else {
                return;
            };
            let run = cx.background_executor().spawn(async move {
                let kept = autostart::saved(&dir);
                autostart::save(
                    &dir,
                    autostart::Saved {
                        remote_before_login: false,
                        ..kept
                    },
                )
            });
            cx.spawn(async move |this, cx| {
                let result = run.await;
                let _ = this.update(cx, |this, cx| {
                    this.autostart.failed = result
                        .err()
                        .map(|error| trf("Could not change start at boot: {}", &[&error]));
                    this.refresh_autostart(cx);
                });
            })
            .detach();
        }

        pub(in crate::settings_window) fn render_autostart(
            &self,
            cx: &mut Context<Self>,
        ) -> Option<Div> {
            let theme = &self.theme;
            let page = &self.autostart;
            let status = page.status.as_ref();
            let enabled = status.is_some_and(|status| status.enabled);
            let ready = status.is_some() && !page.busy;
            let (label, ask) = match enabled {
                true => (tr("Turn off"), Ask::Disable),
                false => (tr("Turn on"), Ask::Enable),
            };
            let main = ui::row(theme, "autostart", tr("Start at boot"))
                .description(status.map_or_else(|| tr("Reading…"), describe))
                .control(ui::button(theme, "autostart-toggle", label, ready).when(
                    ready,
                    |button| {
                        button.on_click(
                            cx.listener(move |this, _, _, cx| this.ask_autostart(ask, cx)),
                        )
                    },
                ));
            let before_login = status.filter(|status| status.enabled && status.confirmed).map(|status| {
                let on = status.remote_before_login;
                ui::row(theme, "autostart-before-login", tr("Remote control before login"))
                    .description(tr(
                        "Paired phones and computers can control OFA before you log in. Turning it on asks again.",
                    ))
                    .control(ui::toggle(theme, "autostart-before-login-toggle", on, ready).when(ready, |toggle| {
                        toggle.on_click(cx.listener(move |this, _, _, cx| match on {
                            true => this.before_login_off(cx),
                            false => this.ask_autostart(Ask::Enable, cx),
                        }))
                    }))
            });
            let stop = status.filter(|status| status.active).map(|_| {
                ui::row(theme, "autostart-stop", tr("Stop background service now"))
                    .description(tr(
                        "Ends the service at once; when this window is the service, it closes. Herdr and its terminals keep running.",
                    ))
                    .control(ui::button(theme, "autostart-stop-button", tr("Stop now"), ready).when(ready, |button| {
                        button.on_click(cx.listener(|this, _, _, cx| this.ask_autostart(Ask::StopNow, cx)))
                    }))
            });
            Some(
                div()
                    .flex()
                    .flex_col()
                    .child(ui::section(theme, trk("Start at boot"), None))
                    .child(main)
                    .children(before_login)
                    .children(stop)
                    .children(status.and_then(notes).map(|text| self.control_note(text)))
                    .children(page.failed.clone().map(|text| self.control_note(text)))
                    .children(
                        page.asking
                            .map(|ask| self.render_autostart_confirm(ask, cx)),
                    ),
            )
        }

        fn render_autostart_confirm(&self, ask: Ask, cx: &mut Context<Self>) -> Div {
            let theme = &self.theme;
            let (title, text, confirm) = match ask {
                Ask::Enable => (
                    tr("Start OFA at boot?"),
                    tr(
                        "OFA will start when this computer boots, before anyone logs in, and keep running after you log out. With the switch below on, a paired phone or computer can control it then: type into terminals (with the terminal secret) and start tasks and agents with your accounts; what it did is shown when you log in. Before login your keyring is locked, so saved secrets do not work, and SSH keys with a passphrase cannot be used. An encrypted home folder is not supported. Whether you are logged in is read from the system, never from another program.",
                    ),
                    tr("Turn on"),
                ),
                Ask::Disable => (
                    tr("Turn off start at boot?"),
                    tr(
                        "OFA will no longer start at boot. A service running now stops at the next logout or reboot; Stop now ends it at once.",
                    ),
                    tr("Turn off"),
                ),
                Ask::StopNow => (
                    tr("Stop the background service now?"),
                    tr(
                        "The service ends at once; when this window is the service, it closes too. Herdr and its terminals keep running. Start at boot stays as it is.",
                    ),
                    tr("Stop now"),
                ),
            };
            let switch = (ask == Ask::Enable).then(|| {
                let on = self.autostart.before_login;
                ui::row(
                    theme,
                    "autostart-confirm-before-login",
                    tr("Allow remote control before login"),
                )
                .control(
                    ui::toggle(theme, "autostart-confirm-before-login-toggle", on, true).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.autostart.before_login = !on;
                            cx.notify();
                        }),
                    ),
                )
            });
            div()
                .child(
                    ui::row(theme, "autostart-confirm", title)
                        .description(text)
                        .control(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    ui::button(theme, "autostart-confirm-button", confirm, true)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.run_autostart(ask, cx)
                                        })),
                                )
                                .child(
                                    ui::button(
                                        theme,
                                        "autostart-cancel-button",
                                        tr("Cancel"),
                                        true,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.autostart.asking = None;
                                            cx.notify();
                                        },
                                    )),
                                ),
                        ),
                )
                .children(switch)
        }
    }

    /// The service in one line.
    pub(super) fn describe(status: &Status) -> &'static str {
        match (status.enabled, status.active) {
            (true, true) => tr("On: starts at boot, and runs now."),
            (true, false) => tr("On: starts at the next boot."),
            (false, true) => tr("Off: the service running now stops at the next logout or reboot."),
            (false, false) => tr("Off."),
        }
    }

    /// What the user should know beyond on and off, if anything.
    pub(super) fn notes(status: &Status) -> Option<String> {
        let mut notes = Vec::new();
        if let Unit::User {
            exec,
            exists: false,
        } = &status.unit
        {
            notes.push(trf(
                "The service starts {}, which no longer exists. Turn start at boot on again.",
                &[&exec.display()],
            ));
        }
        if status.enabled && !status.confirmed {
            notes.push(
                tr("Turned on outside Settings: remote control waits for login until you turn it on here.")
                    .to_owned(),
            );
        }
        if status.enabled && status.linger == Some(false) {
            notes.push(trf(
                "Without lingering, logging out ends Herdr and its terminals. To keep them running, run: {}",
                &[&autostart::LINGER_COMMAND],
            ));
        }
        (!notes.is_empty()).then(|| notes.join(" "))
    }
}
