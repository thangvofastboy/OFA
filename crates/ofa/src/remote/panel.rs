//! The remote-control window: where OFA listens, the pairing code (shown
//! only here, never on the command line), whether a phone may approve, and the
//! paired phones, each of which can be removed. It draws the [`Remote`]
//! global; the code and the list change only through the buttons.
use super::{
    Addresses, PhoneCleanup, Reach, Settings,
    devices::{CONNECTED_WITHIN, Presence},
    pump::{Remote, pairing_url, url},
    qr, reach_of,
    tailscale_line::{self, Action, Platform},
};
use crate::{
    config::{FontConfig, Theme, corners},
    fonts::StyledFont,
    i18n::{tr, trf, trk},
};
use gpui::{prelude::*, *};
use std::time::{Duration, Instant};

#[derive(Default)]
struct PanelHandle(Option<WindowHandle<Panel>>);
impl Global for PanelHandle {}

/// Opens the window, or brings back the one already open.
pub(crate) fn open(theme: Theme, font: FontConfig, cx: &mut App) {
    cx.defer(move |cx| {
        if let Some(handle) = cx.default_global::<PanelHandle>().0
            && handle
                .update(cx, |panel, window, cx| {
                    panel.theme = theme.clone();
                    panel.font = font.clone();
                    cx.notify();
                    window.activate_window();
                })
                .is_ok()
        {
            return;
        }
        let bounds = Bounds::centered(None, size(px(600.), px(760.)), cx);
        match cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(380.), px(320.))),
                titlebar: Some(crate::titlebar::options(tr("Remote control"))),
                app_owns_titlebar_drag: cfg!(target_os = "macos"),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| Panel::new(theme, font, cx)),
        ) {
            Ok(handle) => cx.set_global(PanelHandle(Some(handle))),
            Err(_) => tracing::error!("Unable to open the remote-control window"),
        }
    });
}

/// Whether the window is open, as while a phone pairs.
pub(super) fn is_open(cx: &App) -> bool {
    cx.try_global::<PanelHandle>()
        .and_then(|handle| handle.0)
        .is_some_and(|handle| handle.read(cx).is_ok())
}

struct Panel {
    /// This machine's network addresses, found when the window opens and on
    /// Refresh, never while drawing.
    addresses: Addresses,
    /// Counts Refresh clicks, so a slow answer from an older one is dropped.
    detection: u64,
    font: FontConfig,
    scroll: ScrollHandle,
    /// Where the local Tailscale stands, asked with the addresses.
    tailscale: Option<crate::tailscale::State>,
    theme: Theme,
}

/// Where a phone reaches OFA, in the order the choice shows them.
const NETWORKS: [(Reach, &str); 3] = [
    (Reach::LocalNetwork, trk("Local network")),
    (Reach::Tailscale, trk("Tailscale")),
    (Reach::ThisMachine, trk("This machine")),
];

/// The phone clean up modes, in the order they are offered.
const PHONE_CLEANUP: &[(PhoneCleanup, &str)] = &[
    (PhoneCleanup::Off, trk("Off")),
    (PhoneCleanup::Ask, trk("Ask, confirm here")),
    (
        PhoneCleanup::ConfirmOnPhone,
        trk("Pick and confirm on the phone"),
    ),
];

impl Panel {
    fn new(theme: Theme, font: FontConfig, cx: &mut Context<Self>) -> Self {
        // The countdown on the code ticks once a second while the window is open.
        let timer = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            loop {
                timer.timer(Duration::from_secs(1)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut panel = Self {
            addresses: Addresses::default(),
            detection: 0,
            font,
            scroll: ScrollHandle::new(),
            tailscale: None,
            theme,
        };
        panel.detect_addresses(cx);
        panel
    }

    /// Reads this machine's addresses on a worker: listing interfaces is a
    /// system call, kept off the UI thread like every other one.
    fn detect_addresses(&mut self, cx: &mut Context<Self>) {
        self.detection += 1;
        let detection = self.detection;
        let found = cx
            .background_executor()
            .spawn(async { Addresses::detect() });
        cx.spawn(async move |this, cx| {
            let addresses = found.await;
            let _ = this.update(cx, |panel, cx| {
                if panel.detection == detection {
                    panel.addresses = addresses;
                    cx.notify();
                }
            });
        })
        .detach();
        // Apart from the addresses: the CLI may take seconds to answer.
        let tailscale = cx
            .background_executor()
            .spawn(async { crate::tailscale::state() });
        cx.spawn(async move |this, cx| {
            let state = tailscale.await;
            let _ = this.update(cx, |panel, cx| {
                if panel.detection == detection {
                    panel.tailscale = Some(state);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Where Tailscale stands and what to do, once it has been asked.
    fn tailscale_line(&self) -> Option<Div> {
        let state = self.tailscale.as_ref()?;
        let line = tailscale_line::line(
            state,
            self.addresses.tailscale.is_some(),
            Platform::current(),
        );
        let text = match line.hint {
            Some(hint) => format!("{} {}", tr(line.text), tr(hint)),
            None => tr(line.text).to_owned(),
        };
        let mut actions = div().flex().flex_wrap().items_center().gap(px(6.));
        for (index, action) in line.actions.into_iter().enumerate() {
            actions = match action {
                Action::Open { label, url } => actions.child(
                    self.button(
                        SharedString::from(format!("remote-tailscale-open-{index}")),
                        tr(label),
                        true,
                    )
                    .on_click(move |_, _, cx| cx.open_url(&url)),
                ),
                Action::Copy { command } => actions
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(corners::control()))
                            .bg(rgb(self.theme.active))
                            .text_size(px(self.font.size - 1.))
                            .child(command),
                    )
                    .child(
                        self.button(
                            SharedString::from(format!("remote-tailscale-copy-{index}")),
                            tr("Copy"),
                            true,
                        )
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(command.to_owned()));
                        }),
                    ),
            };
        }
        Some(
            div()
                .debug_selector(|| "remote-tailscale".into())
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(self.muted(text))
                .child(actions),
        )
    }

    fn button(&self, id: impl Into<ElementId>, label: &str, enabled: bool) -> Stateful<Div> {
        let theme = &self.theme;
        let button = div()
            .id(id)
            .flex_none()
            .px(px(12.))
            .py(px(5.))
            .rounded(px(corners::control() * 1.5))
            .child(label.to_owned());
        crate::button_style::tinted(button, theme, crate::button_style::accent(theme), enabled)
    }

    fn muted(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(self.font.size - 1.))
            .text_color(rgb(self.theme.subtext()))
            .child(text.into())
    }

    /// A section's title, numbered when it is a step of setting up.
    fn heading(&self, text: &str) -> Div {
        div()
            .mt(px(10.))
            .text_size(px(self.font.size - 1.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(self.theme.ink(self.theme.primary())))
            .child(text.to_owned())
    }

    /// A rounded card holding one section's rows.
    fn card(&self) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(12.))
            .rounded(px(corners::panel() * 1.5))
            .bg(rgb(self.theme.surface))
    }

    /// A title and its note on the left, `control` on the right.
    fn row(&self, title: &str, note: impl Into<SharedString>, control: impl IntoElement) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().child(title.to_owned()))
                    .child(self.muted(note)),
            )
            .child(control)
    }

    /// A switch that applies `set` to the running settings, at once.
    fn switch(
        &self,
        id: &'static str,
        on: bool,
        set: fn(&mut Settings, bool),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex_none()
            .cursor_pointer()
            .child(crate::toggles::switch(&self.theme, 20., on))
            .on_click(cx.listener(move |_, _, _, cx| {
                change(cx, |next| set(next, !on));
            }))
    }

    /// One numbered step of pairing.
    fn step(&self, number: usize, text: &str) -> Div {
        let theme = &self.theme;
        div()
            .flex()
            .items_start()
            .gap(px(8.))
            .child(
                div()
                    .flex_none()
                    .size(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(rgb(theme.primary()))
                    .text_color(rgb(theme.text_on(theme.primary())))
                    .text_size(px(self.font.size - 2.))
                    .child(number.to_string()),
            )
            .child(div().flex_1().min_w_0().child(text.to_owned()))
    }

    /// The choice of network, each with the address this machine has there;
    /// one it has no address on is dimmed. Picking one moves the listener.
    fn network_choice(&self, settings: &Settings, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let chosen = reach_of(settings.bind);
        div()
            .flex()
            .gap(px(6.))
            .flex_wrap()
            .children(NETWORKS.iter().map(|(reach, label)| {
                let reach = *reach;
                let address = self.addresses.address(reach);
                let selected = chosen == Some(reach);
                let detail =
                    address.map_or_else(|| tr("none found").to_owned(), |ip| ip.to_string());
                div()
                    .id(SharedString::from(format!("remote-network-{reach:?}")))
                    .debug_selector(move || format!("remote-network-{reach:?}"))
                    .flex()
                    .flex_col()
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(corners::control() * 1.5))
                    .border_1()
                    .border_color(rgb(if selected {
                        theme.primary()
                    } else {
                        theme.active
                    }))
                    .when(selected, |chip| {
                        chip.bg(rgb(theme.primary()))
                            .text_color(rgb(theme.text_on(theme.primary())))
                    })
                    .when(address.is_none(), |chip| chip.opacity(0.45))
                    .when(address.is_some() && !selected, |chip| {
                        chip.cursor_pointer()
                            .hover(|chip| chip.bg(rgb(theme.active)))
                    })
                    .child(tr(label).to_owned())
                    .child(div().text_size(px(self.font.size - 2.)).child(detail))
                    .when_some(address.filter(|_| !selected), |chip, ip| {
                        chip.on_click(cx.listener(move |_, _, _, cx| {
                            change(cx, |next| next.bind = ip);
                        }))
                    })
            }))
    }

    /// The phone clean up modes as chips; picking one restarts the listener,
    /// as every other change here does.
    fn cleanup_choice(&self, chosen: PhoneCleanup, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        div()
            .flex()
            .gap(px(6.))
            .flex_wrap()
            .children(PHONE_CLEANUP.iter().map(|(mode, label)| {
                let mode = *mode;
                let selected = mode == chosen;
                div()
                    .id(SharedString::from(format!("remote-cleanup-{mode:?}")))
                    .debug_selector(move || format!("remote-cleanup-{mode:?}"))
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(corners::control() * 1.5))
                    .border_1()
                    .border_color(rgb(if selected {
                        theme.primary()
                    } else {
                        theme.active
                    }))
                    .when(selected, |chip| {
                        chip.bg(rgb(theme.primary()))
                            .text_color(rgb(theme.text_on(theme.primary())))
                    })
                    .when(!selected, |chip| {
                        chip.cursor_pointer()
                            .hover(|chip| chip.bg(rgb(theme.active)))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                change(cx, |next| next.phone_cleanup = mode);
                            }))
                    })
                    .child(tr(label).to_owned())
            }))
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = crate::titlebar::header(&self.theme, window, |window, _| {
            window.remove_window();
        });
        let red = self.theme.danger();
        let mut list = div()
            .id("remote-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(16.));
        let Some(remote) = cx.try_global::<Remote>() else {
            list = list.child(self.muted(tr("Remote control is starting.")));
            return self.frame(header, list);
        };
        let (listening, error, path) = (
            remote.running.as_ref().map(|running| running.address),
            remote.error.clone(),
            remote.path.clone(),
        );
        let settings = remote.settings.clone();
        let store = remote.store.clone();
        let now = Instant::now();

        // Status, with the one switch everything else depends on.
        let (status, color) = match (&error, listening) {
            (Some(error), _) => (error.clone(), red),
            (None, Some(address)) => (
                trf("Listening on {}", &[&url(address)]),
                self.theme.ink(self.theme.palette[2]),
            ),
            (None, None) => (
                match &path {
                    Some(path) => trf("Off. Settings file: {}", &[&path.display()]),
                    None => tr("Off. The settings file could not be located.").to_owned(),
                },
                self.theme.subtext(),
            ),
        };
        let enable = self.switch(
            "remote-enable",
            settings.enabled,
            |settings, on| settings.enabled = on,
            cx,
        );
        list = list.child(
            self.card().child(
                div()
                    .debug_selector(|| "remote-status".into())
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .size(px(10.))
                            .flex_none()
                            .rounded_full()
                            .bg(rgb(color)),
                    )
                    .child(div().flex_1().min_w_0().child(self.row(
                        tr("Remote control"),
                        status,
                        enable,
                    ))),
            ),
        );

        // 1. Where the phone reaches OFA.
        list = list.child(self.heading(tr("1. NETWORK")));
        let mut network = self.card().child(self.muted(tr(
            "The phone and this machine must share a network: the same Wi-Fi, or both signed in to Tailscale. Tailscale also works away from home.",
        )));
        network = network
            .child(self.network_choice(&settings, cx))
            .children(self.tailscale_line())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(self.muted(trf("Port {}", &[&settings.port])))
                    .child(div().flex_1())
                    .child(
                        self.button("remote-refresh", tr("Refresh"), true)
                            .on_click(cx.listener(|this, _, _, cx| this.detect_addresses(cx))),
                    ),
            );
        if let Some(address) = listening {
            let link = url(address);
            network = network.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .debug_selector(|| "remote-url".into())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(link.clone()),
                    )
                    .child(
                        self.button("remote-copy-url", tr("Copy link"), true)
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                            }),
                    ),
            );
        }
        list = list.child(network);

        // 2. Pairing, step by step, with the code.
        list = list.child(self.heading(tr("2. PAIR A PHONE")));
        let mut pairing = self
            .card()
            .child(self.step(1, tr("Install the OFA Remote app (APK) on the phone, or open its browser.")))
            .child(self.step(2, tr("In the app, tap Scan QR code and point the camera at the code below. In a browser, open the link above.")))
            .child(self.step(3, tr("If asked, type the six digits. The phone stays paired until you revoke it.")));
        match listening {
            None => {
                pairing = pairing
                    .child(self.muted(tr("Turn on remote control above to show a pairing code.")));
            }
            Some(address) => {
                pairing = match store.code(now) {
                    Some(code) => {
                        let mut with_code = pairing;
                        if let Ok(modules) = qr::encode(&pairing_url(address, &code.digits)) {
                            with_code = with_code.child(
                                div().flex().justify_center().child(
                                    div()
                                        .debug_selector(|| "remote-qr".into())
                                        .p(px(8.))
                                        .rounded(px(corners::panel()))
                                        .bg(rgb(0xffffff))
                                        .child(qr_code(modules)),
                                ),
                            );
                        }
                        with_code
                            .child(
                                div()
                                    .flex()
                                    .justify_center()
                                    .debug_selector(|| "remote-code".into())
                                    .text_size(px(self.font.size + 14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(code.digits.clone()),
                            )
                            .child(div().flex().justify_center().child(self.muted(trf(
                                "Valid for {} more seconds, and five tries.",
                                &[&code.expires.saturating_duration_since(now).as_secs()],
                            ))))
                    }
                    None => pairing.child(self.muted(tr("No pairing is open."))),
                };
                let pairing_store = store.clone();
                pairing = pairing.child(
                    div().flex().justify_center().child(
                        self.button("remote-new-code", tr("New pairing code"), true)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                if let Err(error) = pairing_store.begin_pairing(Instant::now()) {
                                    tracing::warn!(%error, "Cannot start a pairing");
                                }
                                cx.notify();
                            })),
                    ),
                );
            }
        }
        list = list.child(pairing);

        // 3. What a paired phone may do.
        list = list.child(self.heading(tr("3. PERMISSIONS")));
        let approve = self.switch(
            "remote-approve",
            settings.allow_approve,
            |settings, on| settings.allow_approve = on,
            cx,
        );
        let terminal = self.switch(
            "remote-terminal",
            settings.allow_terminal,
            |settings, on| settings.allow_terminal = on,
            cx,
        );
        let terminal_note = if !settings.allow_terminal {
            tr("Off: the phone cannot see or type into terminals.")
        } else if settings.terminal_secret.is_set() {
            tr("A paired phone with the secret key can see the focused terminal and type into it.")
        } else if super::config::tailnet_or_loopback(settings.bind) {
            tr("A paired phone can see the focused terminal and type into it.")
        } else {
            tr(
                "The phone terminal is refused on a local network address. Set terminal_secret in ofa-remote.toml, or use Tailscale or this machine.",
            )
        };
        let cleanup_note = match settings.phone_cleanup {
            PhoneCleanup::Off => tr("Off: the phone cannot open or run Clean up."),
            PhoneCleanup::Ask => tr(
                "A paired phone may open Clean up here; you review and confirm at this computer.",
            ),
            PhoneCleanup::ConfirmOnPhone => tr(
                "A paired phone may pick items and confirm their removal itself. System groups, Docker volumes and containers still confirm here.",
            ),
        };
        let cleanup_on_phone = settings.phone_cleanup == PhoneCleanup::ConfirmOnPhone;
        list = list.child(
            self.card()
                .child(self.row(
                    tr("Allow approving"),
                    tr("A paired phone may approve what the autopilot proposes. Rejecting and the emergency stop are always allowed."),
                    approve,
                ))
                .child(self.row(tr("Phone terminal"), terminal_note, terminal))
                .child(div().child(tr("Phone clean up").to_owned()))
                .child(self.cleanup_choice(settings.phone_cleanup, cx))
                .child(self.muted(cleanup_note))
                .when(cleanup_on_phone, |card| {
                    card.child(div().text_color(rgb(red)).child(tr(
                        "Caches, Trash and temp files can then be deleted with nobody at this computer, after a 10 second countdown you can cancel here. An older OFA cannot read this setting.",
                    )))
                }),
        );

        // When the phone cannot connect.
        list = list.child(self.heading(tr("IF THE PHONE CANNOT CONNECT")));
        let mut help = self.card();
        if listening.is_some_and(|address| address.ip().is_loopback()) {
            help = help.child(div().text_color(rgb(red)).child(tr(
                "OFA listens on this machine only, so a phone cannot reach it. Pick Local network or Tailscale above.",
            )));
        }
        help = help
            .child(self.muted(tr(
                "Check that both are on the same Wi-Fi, or that Tailscale is on in both.",
            )))
            .child(self.muted(trf(
                "A firewall may block the port. On Ubuntu: sudo ufw allow {}/tcp",
                &[&settings.port],
            )))
            .child(self.muted(tr(
                "The connection is plain HTTP: on a shared Wi-Fi, prefer Tailscale.",
            )));
        list = list.child(help);

        // The phones already paired.
        let phones = store.presence();
        list = list.child(self.heading(tr("PAIRED PHONES")));
        let mut paired_card = self.card();
        if phones.is_empty() {
            paired_card = paired_card.child(self.muted(tr("No phone is paired.")));
        }
        for (index, phone) in phones.iter().enumerate() {
            let id = phone.device.id.clone();
            let forget = store.clone();
            let paired = chrono::DateTime::from_timestamp(phone.device.created, 0)
                .map(|at| {
                    at.with_timezone(&chrono::Local)
                        .format("%Y-%m-%d")
                        .to_string()
                })
                .unwrap_or_default();
            let (status, connected) = describe(phone, now);
            paired_card =
                paired_card.child(
                    div()
                        .id(("remote-device", index))
                        .debug_selector(move || format!("remote-device-{index}"))
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().size(px(8.)).flex_none().rounded_full().bg(rgb(
                            if connected {
                                self.theme.ink(self.theme.palette[2])
                            } else {
                                self.theme.muted
                            },
                        )))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().child(format!("{} · {paired}", phone.device.name)))
                                .child(self.muted(status)),
                        )
                        .child(
                            self.button(("remote-remove", index), tr("Revoke"), true)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    forget.revoke(&id);
                                    save(forget.clone(), cx);
                                    cx.notify();
                                })),
                        ),
                );
        }
        if !phones.is_empty() {
            let all = store.clone();
            paired_card = paired_card.child(
                div().flex().justify_end().child(
                    self.button("remote-remove-all", tr("Revoke all phones"), true)
                        .text_color(rgb(red))
                        .border_color(rgb(red))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            all.revoke_all();
                            save(all.clone(), cx);
                            cx.notify();
                        })),
                ),
            );
        }
        list = list.child(paired_card);
        self.frame(header, list)
    }
}

impl Panel {
    fn frame<H>(&self, header: H, list: impl IntoElement) -> impl IntoElement
    where
        H: IntoIterator,
        H::Item: IntoElement,
    {
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(self.theme.background))
            .text_color(rgb(self.theme.foreground))
            .text_font(&self.font)
            .text_size(px(self.font.size))
            .children(header)
            .child(list)
    }
}

/// Applies `edit` to the settings running now, not a copy taken when the
/// window last drew, so a change made elsewhere meanwhile is kept.
fn change(cx: &mut Context<Panel>, edit: impl FnOnce(&mut Settings)) {
    let Some(mut next) = cx
        .try_global::<Remote>()
        .map(|remote| remote.settings.clone())
    else {
        return;
    };
    edit(&mut next);
    super::pump::apply(next, cx);
    cx.notify();
}

/// Writes the paired phones off the UI thread.
fn save(store: std::sync::Arc<super::devices::Store>, cx: &mut App) {
    cx.background_executor()
        .spawn(async move {
            if let Err(error) = store.save() {
                tracing::warn!(%error, "Cannot save the paired phones");
            }
        })
        .detach();
}

/// Where a phone stands: connected now, last seen, or not heard from since
/// OFA started; and whether it counts as connected.
fn describe(phone: &Presence, now: Instant) -> (String, bool) {
    let Some(seen) = phone.seen else {
        return (tr("Not connected since OFA started").to_owned(), false);
    };
    let from = seen
        .peer
        .map_or_else(String::new, |peer| format!(" · {peer}"));
    let ago = now.saturating_duration_since(seen.at);
    if ago <= CONNECTED_WITHIN {
        return (format!("{}{from}", tr("Connected now")), true);
    }
    let minutes = ago.as_secs() / 60;
    let when = if minutes == 0 {
        trf("Last seen {} seconds ago", &[&ago.as_secs()])
    } else {
        trf("Last seen {} minutes ago", &[&minutes])
    };
    (format!("{when}{from}"), false)
}

/// The pairing link as a QR code: dark modules on white, with the standard
/// four-module quiet zone, whatever the theme, so a camera reads it.
fn qr_code(code: qr::Code) -> impl IntoElement {
    const SIDE: f32 = 200.;
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let modules = code.size();
            let total = modules + 8;
            let cell = (SIDE / total as f32).floor().max(1.);
            let edge = cell * total as f32;
            let at = |x: f32, y: f32, w: f32, h: f32| {
                Bounds::new(bounds.origin + point(px(x), px(y)), size(px(w), px(h)))
            };
            window.paint_quad(fill(at(0., 0., edge, edge), rgb(0xffffff)));
            for y in 0..modules {
                let mut x = 0;
                while x < modules {
                    if !code.dark(x, y) {
                        x += 1;
                        continue;
                    }
                    let start = x;
                    while x < modules && code.dark(x, y) {
                        x += 1;
                    }
                    window.paint_quad(fill(
                        at(
                            (start + 4) as f32 * cell,
                            (y + 4) as f32 * cell,
                            (x - start) as f32 * cell,
                            cell,
                        ),
                        rgb(0x000000),
                    ));
                }
            }
        },
    )
    .w(px(SIDE))
    .h(px(SIDE))
}
