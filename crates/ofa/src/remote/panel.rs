//! The remote-control window: where OFA listens, the pairing code (shown
//! only here, never on the command line), whether a phone may approve, and the
//! paired phones, each of which can be removed. It draws the [`Remote`]
//! global; the code and the list change only through the buttons.
use super::{
    devices::{CONNECTED_WITHIN, Presence},
    pump::{Remote, pairing_url, url},
    qr,
};
use crate::{
    config::{FontConfig, Theme, corners},
    fonts::StyledFont,
    i18n::{tr, trf},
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
        let bounds = Bounds::centered(None, size(px(560.), px(560.)), cx);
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

struct Panel {
    font: FontConfig,
    scroll: ScrollHandle,
    theme: Theme,
}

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
        Self {
            font,
            scroll: ScrollHandle::new(),
            theme,
        }
    }

    fn button(&self, id: impl Into<ElementId>, label: &str, enabled: bool) -> Stateful<Div> {
        let theme = &self.theme;
        let active = theme.active;
        div()
            .id(id)
            .flex_none()
            .px_2()
            .py_1()
            .rounded(px(corners::CONTROL))
            .bg(rgb(theme.surface))
            .border_1()
            .border_color(rgb(theme.active))
            .when(enabled, |button| {
                button
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(active)))
            })
            .when(!enabled, |button| button.text_color(rgb(theme.muted)))
            .child(label.to_owned())
    }

    fn muted(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(self.font.size - 1.))
            .text_color(rgb(self.theme.subtext()))
            .child(text.into())
    }

    fn heading(&self, text: &str) -> Div {
        div()
            .text_color(rgb(self.theme.muted))
            .child(text.to_owned())
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = crate::titlebar::header(&self.theme, window, |window, _| {
            window.remove_window();
        });
        let red = self.theme.ink(0xd96b6b);
        let mut list = div()
            .id("remote-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap_2()
            .p_3();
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
        list = list.child(self.heading(tr("STATUS")));
        list = match (&error, listening) {
            (Some(error), _) => list.child(div().text_color(rgb(red)).child(error.clone())),
            (None, Some(address)) => {
                list.child(div().child(trf("Listening on {}", &[&url(address)])))
            }
            (None, None) => list.child(self.muted(match &path {
                Some(path) => trf("Off. Settings file: {}", &[&path.display()]),
                None => tr("Off. The settings file could not be located.").to_owned(),
            })),
        };
        let enable = settings.clone();
        list = list.child(
            self.button(
                "remote-enable",
                if settings.enabled {
                    tr("Turn off remote control")
                } else {
                    tr("Turn on remote control")
                },
                true,
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                let mut next = enable.clone();
                next.enabled = !next.enabled;
                super::pump::apply(next, cx);
                cx.notify();
            })),
        );
        let terminal = settings.clone();
        list = list.child(
            self.button(
                "remote-terminal",
                if settings.allow_terminal {
                    tr("Turn off the phone terminal")
                } else {
                    tr("Allow the phone terminal")
                },
                true,
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                let mut next = terminal.clone();
                next.allow_terminal = !next.allow_terminal;
                super::pump::apply(next, cx);
                cx.notify();
            })),
        );
        if settings.allow_terminal {
            list = list.child(self.muted(if settings.terminal_secret.is_set() {
                tr("A paired phone with the secret key can see the focused terminal and type into it.")
            } else if super::config::tailnet_or_loopback(settings.bind) {
                tr("A paired phone can see the focused terminal and type into it.")
            } else {
                tr("The phone terminal is refused on a local network address. Set terminal_secret in ofa-remote.toml, or use Tailscale or this machine.")
            }));
        }
        if let Some(address) = listening {
            list = list
                .child(self.muted(tr(
                    "Open that address on your phone, over the same network or Tailscale, and enter the code below. There is no encryption on a plain network.",
                )))
                .child(self.muted(if settings.allow_approve {
                    tr("This phone may approve proposals (allow_approve is on).")
                } else {
                    tr("Phones can watch and reject but not approve (allow_approve is off).")
                }));
            list = list.child(self.heading(tr("PAIRING")));
            if address.ip().is_loopback() {
                list = list.child(self.muted(tr(
                    "OFA listens on this machine only, so a phone cannot reach it. Set bind to this machine's network or Tailscale address in the settings file.",
                )));
            }
            list = match store.code(now) {
                Some(code) => {
                    let mut with_code = list
                        .child(self.muted(tr("Scan with the phone's camera, or enter the code:")));
                    if let Ok(modules) = qr::encode(&pairing_url(address, &code.digits)) {
                        with_code = with_code.child(
                            div()
                                .debug_selector(|| "remote-qr".into())
                                .child(qr_code(modules)),
                        );
                    }
                    with_code
                        .child(
                            div()
                                .debug_selector(|| "remote-code".into())
                                .text_size(px(self.font.size + 14.))
                                .child(code.digits.clone()),
                        )
                        .child(self.muted(trf(
                            "Valid for {} more seconds, and five tries.",
                            &[&code.expires.saturating_duration_since(now).as_secs()],
                        )))
                }
                None => list.child(self.muted(tr("No pairing is open."))),
            };
            let pairing = store.clone();
            list = list.child(
                self.button("remote-new-code", tr("New pairing code"), true)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Err(error) = pairing.begin_pairing(Instant::now()) {
                            tracing::warn!(%error, "Cannot start a pairing");
                        }
                        cx.notify();
                    })),
            );
        }
        let phones = store.presence();
        list = list.child(self.heading(tr("PAIRED PHONES")));
        if phones.is_empty() {
            list = list.child(self.muted(tr("No phone is paired.")));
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
            list = list.child(
                div()
                    .id(("remote-device", index))
                    .debug_selector(move || format!("remote-device-{index}"))
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_2()
                    .rounded(px(corners::CONTROL))
                    .bg(rgb(self.theme.surface))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().child(format!("{} · {paired}", phone.device.name)))
                            .child(
                                div()
                                    .text_size(px(self.font.size - 1.))
                                    .text_color(rgb(if connected {
                                        self.theme.primary()
                                    } else {
                                        self.theme.subtext()
                                    }))
                                    .child(status),
                            ),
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
            list = list.child(
                self.button("remote-remove-all", tr("Revoke all phones"), true)
                    .text_color(rgb(red))
                    .border_color(rgb(red))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        all.revoke_all();
                        save(all.clone(), cx);
                        cx.notify();
                    })),
            );
        }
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
