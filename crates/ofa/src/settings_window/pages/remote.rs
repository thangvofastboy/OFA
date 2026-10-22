//! Remote control: the fields of `ofa-remote.toml` a user changes, and the
//! window that pairs a phone. The server reads the file only when OFA starts,
//! so the page says a restart applies a change. Writes go through
//! `save_native` on a worker; the reload that follows reads the file back.
use super::super::{SettingsWindow, ui};
use super::on_value;
use crate::{
    i18n::{tr, trf, trk},
    remote::{self, Settings},
    search_input::SearchInput,
};
use gpui::{prelude::*, *};
use std::net::IpAddr;

/// The page's state: the file as last read, and its two text fields.
pub(in crate::settings_window) struct RemotePage {
    /// The file, or why it could not be read; the controls stay off then so
    /// a save cannot replace a file the user is fixing.
    pub(in crate::settings_window) saved: Result<Settings, remote::Error>,
    /// Made when the page first shows, which is when a window is at hand
    /// for the blur subscriptions.
    fields: Option<Fields>,
    /// The field holding text that is not a value it takes, kept to be fixed.
    invalid: Option<Field>,
    /// The addresses this machine has, read when the page opens.
    addresses: remote::Addresses,
}

impl Default for RemotePage {
    fn default() -> Self {
        Self {
            saved: Ok(Settings::default()),
            fields: None,
            invalid: None,
            addresses: remote::Addresses::default(),
        }
    }
}

const NETWORKS: [(remote::Reach, &str); 3] = [
    (remote::Reach::ThisMachine, trk("This machine")),
    (remote::Reach::LocalNetwork, trk("Local network")),
    (remote::Reach::Tailscale, trk("Tailscale")),
];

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
        self.remote.addresses = remote::Addresses::detect();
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
        let Some(next) = field.apply(saved, &text) else {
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

    fn save_remote(&mut self, next: Settings, cx: &mut Context<Self>) {
        self.save_native(
            move || {
                let path = remote::settings_path().ok_or(remote::Error::NoStateDirectory)?;
                Ok(next.save(&path)?)
            },
            cx,
        );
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

    /// Whether the phone reaches OFA over this machine, the local network, or
    /// Tailscale; a choice sets the address below to the one this machine has
    /// there, and is dimmed when it has none.
    fn network_control(&self, cx: &mut Context<Self>) -> Div {
        let saved = self.remote.saved.as_ref().ok().cloned();
        let addresses = self.remote.addresses.clone();
        let options = NETWORKS
            .iter()
            .map(|(reach, label)| (*reach, tr(label).into_any_element()))
            .collect();
        let selected = saved
            .as_ref()
            .and_then(|saved| remote::reach_of(saved.bind));
        let live = {
            let addresses = addresses.clone();
            move |reach| addresses.address(reach).is_some()
        };
        ui::segmented_elements(
            &self.theme,
            "remote-network-choice",
            options,
            selected,
            saved.is_some(),
            live,
            on_value(cx, move |this, reach: remote::Reach, _, cx| {
                let (Some(ip), Some(saved)) = (addresses.address(reach), saved.clone()) else {
                    return;
                };
                let mut next = saved;
                next.bind = ip;
                this.remote.invalid = None;
                this.save_remote(next, cx);
            }),
        )
    }

    /// Says which address a choice found, or that none was found.
    fn network_note(&self) -> String {
        let found = &self.remote.addresses;
        match (found.local, found.tailscale) {
            (None, None) => {
                tr("No local network or Tailscale address was found on this machine.").to_owned()
            }
            (local, tailscale) => {
                let show = |ip: Option<IpAddr>| {
                    ip.map_or_else(|| tr("none found").to_owned(), |ip| ip.to_string())
                };
                trf(
                    "Local network: {}. Tailscale: {}. Pick where the phone will reach OFA.",
                    &[&show(local), &show(tailscale)],
                )
            }
        }
    }

    fn remote_toggle(
        &self,
        id: &'static str,
        checked: bool,
        set: fn(&mut Settings, bool),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let saved = self.remote.saved.as_ref().ok().cloned();
        let ready = saved.is_some();
        ui::toggle(&self.theme, id, checked, ready).when_some(saved, |toggle, saved| {
            toggle.on_click(cx.listener(move |this, _, _, cx| {
                let mut next = saved.clone();
                set(&mut next, !checked);
                this.save_remote(next, cx);
            }))
        })
    }

    pub(in crate::settings_window) fn render_remote(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let current = self.remote.saved.as_ref().ok().cloned().unwrap_or_default();
        let enabled = self.remote_toggle(
            "remote-enabled-toggle",
            current.enabled,
            |settings, on| settings.enabled = on,
            cx,
        );
        let approve = self.remote_toggle(
            "remote-approve-toggle",
            current.allow_approve,
            |settings, on| settings.allow_approve = on,
            cx,
        );
        let bind_note = match self.remote.invalid {
            Some(Field::Bind) => tr(
                "Use this machine, a private network, or a Tailscale address; public addresses are refused.",
            ),
            _ => tr("Where the phone reaches OFA, such as a Tailscale or local network address."),
        };
        let port_note = match self.remote.invalid {
            Some(Field::Port) => tr("Enter a port from 1 to 65535."),
            _ => tr("The port the web app is served on."),
        };
        div()
            .flex()
            .flex_col()
            .child(self.control_note(tr("Restart OFA to apply.")))
            .children(
                self.remote
                    .saved
                    .as_ref()
                    .err()
                    .map(|error| self.control_note(error.to_string())),
            )
            .child(ui::section(theme, trk("Remote control"), None))
            .child(
                ui::row(theme, "remote-enabled", tr("Enabled"))
                    .description(tr("Serve the phone web app when OFA starts."))
                    .control(enabled),
            )
            .child(
                ui::row(theme, "remote-network", tr("Show address on"))
                    .description(self.network_note())
                    .control(self.network_control(cx)),
            )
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
            .child(
                ui::row(theme, "remote-approve", tr("Allow approving"))
                    .description(tr(
                        "A paired phone may approve what the autopilot proposes. Rejecting and the emergency stop are always allowed.",
                    ))
                    .control(approve),
            )
            .child(
                ui::row(theme, "remote-pair", tr("Pair a phone"))
                    .description(tr("Opens the window that shows the pairing code."))
                    .control(
                        ui::button(theme, "remote-pair-button", tr("Open pairing window"), true)
                            .on_click(cx.listener(|this, _, _, cx| {
                                remote::open_panel(this.theme.clone(), this.config.ui.clone(), cx);
                            })),
                    ),
            )
    }
}
