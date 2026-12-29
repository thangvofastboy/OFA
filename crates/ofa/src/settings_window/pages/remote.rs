//! Remote control: the window that pairs a phone, which holds the everyday
//! settings (on or off, the network, what a phone may do), and the two fields
//! only an unusual setup changes: a custom address and the port. A change here
//! applies at once, as the window's do.
use super::super::{SettingsWindow, ui};
use crate::{
    i18n::{tr, trf, trk},
    remote::{self, Settings},
    search_input::SearchInput,
};
use gpui::{prelude::*, *};
use std::net::IpAddr;

/// The page's state: the file as last read, and its two text fields.
pub(in crate::settings_window) struct RemotePage {
    /// The paired computer whose approval is being confirmed.
    approving: Option<String>,
    /// The file, or why it could not be read; the controls stay off then so
    /// a save cannot replace a file the user is fixing.
    pub(in crate::settings_window) saved: Result<Settings, remote::Error>,
    /// Made when the page first shows, which is when a window is at hand
    /// for the blur subscriptions.
    fields: Option<Fields>,
    /// The field holding text that is not a value it takes, kept to be fixed.
    invalid: Option<Field>,
    /// The peer link's confirm is showing; only its confirm turns it on.
    peer_confirming: bool,
    /// The remote confirm switch's confirm is showing; only it turns it on.
    pub(in crate::settings_window) remote_confirming: bool,
}

impl Default for RemotePage {
    fn default() -> Self {
        Self {
            approving: None,
            saved: Ok(Settings::default()),
            fields: None,
            invalid: None,
            peer_confirming: false,
            remote_confirming: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Bind,
    Port,
}

impl Field {
    fn text(self, settings: &Settings) -> String {
        match self {
            Self::Bind => settings.bind.to_string(),
            Self::Port => settings.port.to_string(),
        }
    }

    /// `settings` with this field set to `text`, or `None` when the text is
    /// not an allowed address or a port.
    fn apply(self, settings: &Settings, text: &str) -> Option<Settings> {
        let mut next = settings.clone();
        match self {
            Self::Bind => {
                next.bind = text
                    .parse::<IpAddr>()
                    .ok()
                    .filter(|ip| remote::permitted(*ip))?;
            }
            Self::Port => next.port = text.parse::<u16>().ok().filter(|port| *port != 0)?,
        }
        Some(next)
    }
}

struct TextField {
    input: Entity<SearchInput>,
    /// The text the page last put in the field; any other text is an edit
    /// in progress, which a reload must not replace.
    shown: String,
}

struct Fields {
    bind: TextField,
    port: TextField,
    _blur: [Subscription; 2],
}

impl Fields {
    fn get(&mut self, field: Field) -> &mut TextField {
        match field {
            Field::Bind => &mut self.bind,
            Field::Port => &mut self.port,
        }
    }
}

impl SettingsWindow {
    /// Makes the address and port fields the first time the page shows.
    pub(in crate::settings_window) fn open_remote_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refresh_autostart(cx);
        if self.remote.fields.is_some() {
            self.sync_remote_fields(cx);
            return;
        }
        let saved = self.remote.saved.as_ref().ok().cloned().unwrap_or_default();
        let font = self.config.ui.clone();
        let theme = self.theme.clone();
        let mut make = |field: Field, placeholder: &str| {
            let input = cx.new(SearchInput::new);
            let shown = field.text(&saved);
            input.update(cx, |input, cx| {
                input.set_text_selected(&shown, cx);
                input.set_placeholder(placeholder, cx);
                input.set_appearance(font.clone(), theme.clone(), cx);
            });
            let focus = input.read(cx).focus.clone();
            let blur = cx.on_blur(&focus, window, move |this, _, cx| {
                this.finish_remote_edit(field, true, cx);
            });
            (TextField { input, shown }, blur)
        };
        let (bind, bind_blur) = make(Field::Bind, "127.0.0.1");
        let (port, port_blur) = make(Field::Port, "7878");
        self.remote.fields = Some(Fields {
            bind,
            port,
            _blur: [bind_blur, port_blur],
        });
        cx.notify();
    }

    pub(in crate::settings_window) fn refresh_remote_appearance(&mut self, cx: &mut Context<Self>) {
        let Some(fields) = &self.remote.fields else {
            return;
        };
        for input in [&fields.bind.input, &fields.port.input] {
            input.update(cx, |input, cx| {
                input.set_appearance(self.config.ui.clone(), self.theme.clone(), cx);
            });
        }
    }

    /// Shows the saved values in fields that are not being edited.
    pub(in crate::settings_window) fn sync_remote_fields(&mut self, cx: &mut Context<Self>) {
        let Ok(saved) = &self.remote.saved else {
            return;
        };
        let Some(fields) = &mut self.remote.fields else {
            return;
        };
        for field in [Field::Bind, Field::Port] {
            let text = field.text(saved);
            let edit = fields.get(field);
            if self.remote.invalid == Some(field) || edit.input.read(cx).text() != edit.shown {
                continue;
            }
            edit.input
                .update(cx, |input, cx| input.set_text_selected(&text, cx));
            edit.shown = text;
        }
    }

    /// Saves both fields' edits when `save`, else puts the saved values back.
    /// Returns false while a field holds what it does not take.
    pub(in crate::settings_window) fn finish_remote_edits(
        &mut self,
        save: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let bind = self.finish_remote_edit(Field::Bind, save, cx);
        let port = self.finish_remote_edit(Field::Port, save, cx);
        bind && port
    }

    fn finish_remote_edit(&mut self, field: Field, save: bool, cx: &mut Context<Self>) -> bool {
        let busy = self.busy();
        let Ok(saved) = &self.remote.saved else {
            return true;
        };
        let Some(fields) = &mut self.remote.fields else {
            return true;
        };
        let edit = fields.get(field);
        let input = edit.input.read(cx);
        if input.is_composing() {
            return false;
        }
        let text = input.text().trim().to_owned();
        if !save || text == edit.shown {
            let text = field.text(saved);
            edit.input
                .update(cx, |input, cx| input.set_text_selected(&text, cx));
            edit.shown = text;
            if self.remote.invalid == Some(field) {
                self.remote.invalid = None;
            }
            cx.notify();
            return true;
        }
        // The pairing window may have changed other keys since the file was
        // read here; the running settings hold them.
        let base = cx
            .try_global::<remote::Remote>()
            .map_or_else(|| saved.clone(), |running| running.settings.clone());
        let Some(next) = field.apply(&base, &text) else {
            self.remote.invalid = Some(field);
            cx.notify();
            return false;
        };
        // Another save or a reload is running: the text stays an edit, which
        // the next blur or Enter saves.
        if busy {
            return true;
        }
        edit.shown = text;
        if self.remote.invalid == Some(field) {
            self.remote.invalid = None;
        }
        self.save_remote(next, cx);
        true
    }

    /// Saves and restarts the listener with `next`, as the pairing window
    /// does, then reads the file back.
    pub(in crate::settings_window) fn save_remote(
        &mut self,
        next: Settings,
        cx: &mut Context<Self>,
    ) {
        remote::apply(next, cx);
        self.reload(cx);
    }

    fn remote_key(
        &mut self,
        field: Field,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event.keystroke.key.as_str(), "enter" | "escape") {
            return;
        }
        cx.stop_propagation();
        window.prevent_default();
        if self.finish_remote_edit(field, event.keystroke.key == "enter", cx) {
            window.focus(&self.focus, cx);
        }
    }

    /// Turning the peer link off applies at once and clears its confirmation;
    /// turning it on asks first.
    fn toggle_peer_link(&mut self, cx: &mut Context<Self>) {
        let Ok(saved) = &self.remote.saved else {
            return;
        };
        if saved.peer_link {
            let next = Settings {
                peer_link: false,
                ..saved.clone()
            };
            self.remote.peer_confirming = false;
            self.save_remote(next, cx);
        } else {
            self.remote.peer_confirming = true;
            cx.notify();
        }
    }

    fn confirm_peer_link(&mut self, cx: &mut Context<Self>) {
        self.remote.peer_confirming = false;
        let Ok(saved) = &self.remote.saved else {
            return;
        };
        let next = Settings {
            peer_link: true,
            ..saved.clone()
        };
        remote::confirm_peer_link(next, cx);
        self.reload(cx);
    }

    fn render_peer_link(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let saved = self.remote.saved.as_ref().ok();
        let on = saved.is_some_and(|saved| saved.peer_link);
        let address = saved
            .and_then(Settings::peer_address)
            .map_or_else(String::new, |address| address.to_string());
        let toggle = ui::toggle(theme, "settings-remote-peer-link", on, saved.is_some())
            .when(saved.is_some(), |toggle| {
                toggle.on_click(cx.listener(|this, _, _, cx| this.toggle_peer_link(cx)))
            });
        let state = cx
            .try_global::<remote::Remote>()
            .map(remote::Remote::peer_state);
        let description = trf(
            "Serves {} on this computer's loopback for another computer's OFA, reached over an SSH forward. It gets a paired phone's rights.",
            &[&address],
        );
        let description = match (on, state) {
            (true, Some(state)) => format!("{description} {}", peer_state(state)),
            _ => description,
        };
        let retry = state.is_some_and(remote::PeerListener::retryable).then(|| {
            ui::button(theme, "remote-peer-retry", tr("Retry"), true).on_click(cx.listener(
                |_, _, _, cx| {
                    remote::retry_peer(cx);
                    cx.notify();
                },
            ))
        });
        let row = ui::row(
            theme,
            "remote-peer-link",
            tr("Let another computer control this one"),
        )
        .description(description)
        .control(div().flex().gap_2().children(retry).child(toggle));
        div().child(row).when(self.remote.peer_confirming, |page| {
            page.child(
                ui::row(theme, "remote-peer-confirm", tr("Turn on the peer link?"))
                    .description(tr(
                        "Anyone who can reach this computer over SSH may pair a computer that then acts like a paired phone. A pairing made with a code issued over SSH has no phone exceptions until you approve it here.",
                    ))
                    .control(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                ui::button(theme, "remote-peer-confirm-button", tr("Turn on"), true)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_peer_link(cx);
                                    })),
                            )
                            .child(
                                ui::button(theme, "remote-peer-cancel-button", tr("Cancel"), true)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.remote.peer_confirming = false;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
        })
    }

    /// Approves a paired computer, as only this confirm does, then keeps it.
    fn approve_peer(&mut self, id: &str, cx: &mut Context<Self>) {
        self.remote.approving = None;
        let Some(store) = cx
            .try_global::<remote::Remote>()
            .map(|remote| remote.store.clone())
        else {
            return;
        };
        if !store.approve(id) {
            return;
        }
        cx.background_executor()
            .spawn(async move {
                if let Err(error) = store.save() {
                    tracing::warn!(%error, "The approved computer was not saved");
                }
            })
            .detach();
        cx.notify();
    }

    /// Paired computers, listed apart from phones; one paired with a code
    /// issued over SSH waits for its Approve here.
    fn render_peers(&self, cx: &mut Context<Self>) -> Option<Div> {
        let peers: Vec<_> = cx
            .try_global::<remote::Remote>()?
            .store
            .devices()
            .into_iter()
            .filter(|device| device.kind == remote::Kind::Peer)
            .collect();
        if peers.is_empty() {
            return None;
        }
        let theme = &self.theme;
        let approving = self.remote.approving.clone();
        let rows = peers.into_iter().map(|device| {
            let row = ui::row(
                theme,
                SharedString::from(format!("remote-peer-{}", device.id)),
                device.name.clone(),
            );
            if device.approved {
                return div().child(row.description(tr("Approved")));
            }
            let summary = approval_summary(&device, local_time);
            if approving.as_deref() != Some(device.id.as_str()) {
                let id = device.id.clone();
                return div().child(
                    row.description(summary).control(
                        ui::button(
                            theme,
                            SharedString::from(format!("remote-peer-approve-{}", device.id)),
                            tr("Approve"),
                            true,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remote.approving = Some(id.clone());
                            cx.notify();
                        })),
                    ),
                );
            }
            let id = device.id.clone();
            let confirm = ui::row(
                theme,
                SharedString::from(format!("remote-peer-approve-confirm-{}", device.id)),
                tr("Approve this computer?"),
            )
            .description(format!(
                "{summary} {}",
                tr("Once approved it has a paired phone's exceptions on this computer.")
            ))
            .control(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        ui::button(
                            theme,
                            SharedString::from(format!("remote-peer-approve-yes-{}", device.id)),
                            tr("Approve"),
                            true,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.approve_peer(&id, cx))),
                    )
                    .child(
                        ui::button(
                            theme,
                            SharedString::from(format!("remote-peer-approve-no-{}", device.id)),
                            tr("Cancel"),
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.remote.approving = None;
                            cx.notify();
                        })),
                    ),
            );
            div().child(row.description(summary)).child(confirm)
        });
        Some(
            div()
                .child(ui::section(theme, trk("Paired computers"), None))
                .children(rows),
        )
    }

    fn remote_field(&self, field: Field, id: &'static str, cx: &mut Context<Self>) -> Div {
        let input = self.remote.fields.as_ref().map(|fields| match field {
            Field::Bind => fields.bind.input.clone(),
            Field::Port => fields.port.input.clone(),
        });
        div()
            .debug_selector(move || id.into())
            .w(px(180.))
            .on_key_down(cx.listener(move |this, event, window, cx| {
                this.remote_key(field, event, window, cx);
            }))
            .when(self.remote.invalid == Some(field), |row| {
                row.border_b_1().border_color(rgb(self.theme.primary()))
            })
            .children(input)
    }

    pub(in crate::settings_window) fn render_remote(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let bind_note = match self.remote.invalid {
            Some(Field::Bind) => tr(
                "Use this machine, a private network, or a Tailscale address; public addresses are refused.",
            ),
            _ => tr("Only for an address the window's network choice does not offer."),
        };
        let port_note = match self.remote.invalid {
            Some(Field::Port) => tr("Enter a port from 1 to 65535."),
            _ => tr("The port the web app is served on."),
        };
        div()
            .flex()
            .flex_col()
            .children(
                self.remote
                    .saved
                    .as_ref()
                    .err()
                    .map(|error| self.control_note(error.to_string())),
            )
            .child(ui::section(theme, trk("Remote control"), None))
            .child(
                ui::row(theme, "remote-pair", tr("Pair a phone"))
                    .description(tr(
                        "Turn remote control on, pick the network, scan the code, and choose what a phone may do.",
                    ))
                    .control(
                        ui::button(theme, "remote-pair-button", tr("Open pairing window"), true)
                            .on_click(cx.listener(|this, _, _, cx| {
                                remote::open_panel(this.theme.clone(), this.config.ui.clone(), cx);
                            })),
                    ),
            )
            .child(self.render_peer_link(cx))
            .child(self.render_remote_confirm(cx))
            .children(self.render_peers(cx))
            .children(self.render_autostart(cx))
            .child(ui::section(theme, trk("Advanced"), None))
            .child(
                ui::row(theme, "remote-bind", tr("Address"))
                    .description(bind_note)
                    .control(self.remote_field(Field::Bind, "settings-remote-bind", cx)),
            )
            .child(
                ui::row(theme, "remote-port", tr("Port"))
                    .description(port_note)
                    .control(self.remote_field(Field::Port, "settings-remote-port", cx)),
            )
    }
}

/// What is known of a paired device before it is approved: its kind, how and
/// when it paired, when its code was issued, and the SSH client it reported,
/// which is labelled as reported since the shell that asked could set it.
pub(in crate::settings_window) fn approval_summary(
    device: &remote::Device,
    when: impl Fn(i64) -> String,
) -> String {
    let paired = match (device.kind, device.origin) {
        (remote::Kind::Peer, remote::Origin::Ssh) => trf(
            "A computer paired with a code issued over SSH on {}.",
            &[&when(device.created)],
        ),
        (remote::Kind::Peer, remote::Origin::Screen) => trf(
            "A computer paired with a code shown on this screen on {}.",
            &[&when(device.created)],
        ),
        (remote::Kind::Phone, _) => trf("A phone paired on {}.", &[&when(device.created)]),
    };
    let mut parts = vec![paired];
    if let Some(issued) = device.code_issued {
        parts.push(trf("Its code was issued on {}.", &[&when(issued)]));
    }
    if let Some(client) = device.reported_from {
        parts.push(trf(
            "The shell that asked for it reported SSH client {}, which is not verified.",
            &[&client.to_string()],
        ));
    }
    parts.join(" ")
}

/// Unix seconds as this computer's local date and time.
fn local_time(unix: i64) -> String {
    chrono::DateTime::from_timestamp(unix, 0).map_or_else(
        || unix.to_string(),
        |at| {
            at.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}

/// The peer listener's state, for the peer link's row.
pub(in crate::settings_window) fn peer_state(state: remote::PeerListener) -> String {
    match state {
        remote::PeerListener::Off => tr("It is off.").to_owned(),
        remote::PeerListener::Unconfirmed => tr("It waits for your confirmation.").to_owned(),
        remote::PeerListener::Serving { .. } => tr("It is serving.").to_owned(),
        remote::PeerListener::Failed { address, reason } => {
            let port = address.port().to_string();
            match reason {
                remote::BindFailure::InUse => {
                    trf("It is not serving: port {} is in use.", &[&port])
                }
                remote::BindFailure::Denied => {
                    trf("It is not serving: port {} is not allowed.", &[&port])
                }
                remote::BindFailure::Other => {
                    trf("It is not serving: port {} could not be opened.", &[&port])
                }
            }
        }
    }
}
