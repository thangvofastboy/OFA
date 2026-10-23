//! The SSH hosts tab: the saved list with connect, edit and delete, and the
//! form below it while one is open.
use super::{Form, HerdrWindow};
use crate::browser::{Slot, Tab};
use crate::config::{Theme, corners};
use crate::fonts::StyledFont;
use crate::i18n::tr;
use crate::ssh_hosts::{Auth, Host};
use gpui::{prelude::*, *};
use std::path::PathBuf;

fn auth_label(auth: &Auth) -> String {
    match auth {
        Auth::Agent => tr("SSH agent").into(),
        Auth::Key { .. } => tr("Key file").into(),
        Auth::Password => tr("Password").into(),
        Auth::KeyboardInteractive => tr("One-time code").into(),
    }
}

fn button(theme: &Theme, id: SharedString, label: &str) -> Stateful<Div> {
    div()
        .id(id)
        .px_2()
        .py(px(3.))
        .rounded(px(corners::CONTROL))
        .border_1()
        .border_color(rgb(theme.active))
        .bg(rgb(theme.surface))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(theme.active)))
        .child(label.to_owned())
}

fn labelled(theme: &Theme, label: &str, input: &Entity<crate::search_input::SearchInput>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_color(rgb(theme.muted)).child(label.to_owned()))
        .child(
            div()
                .px_2()
                .py(px(4.))
                .rounded(px(corners::CONTROL))
                .border_1()
                .border_color(rgb(theme.active))
                .child(input.clone()),
        )
}

impl HerdrWindow {
    /// The page, drawn in `slot` where a tab's content would be.
    pub(crate) fn render_hosts_tab(
        &self,
        slot: Slot,
        _tab: &Tab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.overview_look(cx);
        let theme = look.theme;
        let page = &self.hosts;
        let mut body = div().flex().flex_col().gap_3().p_4().child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex_1().child(tr("SSH hosts")))
                .child(
                    button(theme, SharedString::from("ssh-add"), &tr("Add host"))
                        .on_click(cx.listener(|this, _, _, cx| this.hosts_form(None, cx))),
                ),
        );
        if let Some(notice) = &page.notice {
            body = body.child(
                div()
                    .text_color(rgb(theme.foreground))
                    .child(notice.clone()),
            );
        }
        for host in &page.hosts {
            body = body.child(self.saved_host_row(host, theme, cx));
        }
        if page.hosts.is_empty() && page.form.is_none() {
            body = body.child(
                div()
                    .text_color(rgb(theme.muted))
                    .child(tr("No saved hosts yet. Add one to connect in a new tab.")),
            );
        }
        if let Some(form) = &page.form {
            body = body.child(self.host_form(form, theme, cx));
        }
        div()
            .id(SharedString::from(slot.selector("hosts-tab")))
            .debug_selector(move || slot.selector("hosts-tab"))
            .size_full()
            .min_w_0()
            .overflow_y_scroll()
            .bg(rgb(theme.background))
            .text_color(rgb(theme.foreground))
            .text_font(look.ui)
            .text_size(px(look.ui.size))
            .child(body)
            .into_any_element()
    }

    fn saved_host_row(&self, host: &Host, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let id = host.id.clone();
        let confirming = self.hosts.confirming.as_deref() == Some(host.id.as_str());
        let (connect, edit, delete) = (id.clone(), id.clone(), id.clone());
        let details = format!(
            "{}@{}:{} · {}",
            host.user,
            host.address,
            host.port,
            auth_label(&host.auth)
        );
        div()
            .flex()
            .items_center()
            .gap_2()
            .p_2()
            .rounded(px(corners::CONTROL))
            .border_1()
            .border_color(rgb(theme.active))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().child(host.name.clone()))
                    .child(
                        div()
                            .text_color(rgb(theme.muted))
                            .text_size(px(12.))
                            .child(details),
                    ),
            )
            .child(
                button(
                    theme,
                    SharedString::from(format!("ssh-connect-{}", host.id)),
                    &tr("Connect"),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hosts_connect(connect.clone(), cx);
                })),
            )
            .child(
                button(
                    theme,
                    SharedString::from(format!("ssh-edit-{}", host.id)),
                    &tr("Edit"),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hosts_form(Some(edit.clone()), cx);
                })),
            )
            .child(
                button(
                    theme,
                    SharedString::from(format!("ssh-delete-{}", host.id)),
                    &if confirming {
                        tr("Confirm delete")
                    } else {
                        tr("Delete")
                    },
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hosts_delete(delete.clone(), cx);
                })),
            )
    }

    fn host_form(&self, form: &Form, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let choice = |id: &'static str, label: String, auth: Auth| {
            let selected = std::mem::discriminant(&form.auth) == std::mem::discriminant(&auth);
            let mut style = button(theme, SharedString::from(id), &label);
            if selected {
                style = style.bg(rgb(theme.active));
            }
            style.on_click(cx.listener(move |this, _, _, cx| {
                this.hosts_set_auth(auth.clone(), cx);
            }))
        };
        let mut fields = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(px(corners::PANEL))
            .border_1()
            .border_color(rgb(theme.active))
            .child(labelled(theme, &tr("Name"), &form.name))
            .child(labelled(theme, &tr("User"), &form.user))
            .child(labelled(theme, &tr("Address"), &form.address))
            .child(labelled(theme, &tr("Port"), &form.port))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(choice(
                        "ssh-auth-agent",
                        auth_label(&Auth::Agent),
                        Auth::Agent,
                    ))
                    .child(choice(
                        "ssh-auth-key",
                        auth_label(&Auth::Key {
                            path: PathBuf::new(),
                        }),
                        Auth::Key {
                            path: PathBuf::new(),
                        },
                    ))
                    .child(choice(
                        "ssh-auth-password",
                        auth_label(&Auth::Password),
                        Auth::Password,
                    ))
                    .child(choice(
                        "ssh-auth-code",
                        auth_label(&Auth::KeyboardInteractive),
                        Auth::KeyboardInteractive,
                    )),
            );
        match form.auth {
            Auth::Key { .. } => {
                fields = fields.child(labelled(theme, &tr("Key file"), &form.key));
            }
            Auth::Password => {
                let hint = if form.editing.is_some() {
                    tr("Leave empty to keep the saved password")
                } else {
                    tr("Saved in the system keyring, not in the host list")
                };
                fields = fields
                    .child(labelled(theme, &tr("Password"), &form.password))
                    .child(div().text_color(rgb(theme.muted)).child(hint));
            }
            Auth::Agent | Auth::KeyboardInteractive => {}
        }
        fields.child(
            div()
                .flex()
                .gap_2()
                .child(
                    button(theme, SharedString::from("ssh-save"), &tr("Save"))
                        .on_click(cx.listener(|this, _, _, cx| this.hosts_save(cx))),
                )
                .child(
                    button(theme, SharedString::from("ssh-cancel"), &tr("Cancel"))
                        .on_click(cx.listener(|this, _, _, cx| this.hosts_cancel(cx))),
                ),
        )
    }
}
