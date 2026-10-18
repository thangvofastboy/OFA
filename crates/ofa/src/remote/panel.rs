//! The remote-control window: where OFA listens, the pairing code (shown
//! only here, never on the command line), whether a phone may approve, and the
//! paired phones, each of which can be removed. It draws the [`Remote`]
//! global; the code and the list change only through the buttons.
use super::pump::{Remote, url};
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
        let (listening, error, path) =
            (remote.listening, remote.error.clone(), remote.path.clone());
        let settings = remote.settings.clone();
        let store = remote.store.clone();
        let now = Instant::now();
        list = list.child(self.heading(tr("STATUS")));
        list = match (&error, listening) {
            (Some(error), _) => list.child(div().text_color(rgb(red)).child(error.clone())),
            (None, Some(_)) => list.child(div().child(trf("Listening on {}", &[&url(&settings)]))),
            (None, None) => list.child(self.muted(match &path {
                Some(path) => trf(
                    "Off. Set enabled = true in {} and restart OFA.",
                    &[&path.display()],
                ),
                None => tr("Off. The settings file could not be located.").to_owned(),
            })),
        };
        if listening.is_some() {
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
            list = match store.code(now) {
                Some(code) => list
                    .child(
                        div()
                            .debug_selector(|| "remote-code".into())
                            .text_size(px(self.font.size + 14.))
                            .child(code.digits.clone()),
                    )
                    .child(self.muted(trf(
                        "Valid for {} more seconds, and five tries.",
                        &[&code.expires.saturating_duration_since(now).as_secs()],
                    ))),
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
        let devices = store.devices();
        list = list.child(self.heading(tr("PAIRED PHONES")));
        if devices.is_empty() {
            list = list.child(self.muted(tr("No phone is paired.")));
        }
        for (index, device) in devices.iter().enumerate() {
            let id = device.id.clone();
            let forget = store.clone();
            let paired = chrono::DateTime::from_timestamp(device.created, 0)
                .map(|at| {
                    at.with_timezone(&chrono::Local)
                        .format("%Y-%m-%d")
                        .to_string()
                })
                .unwrap_or_default();
            list = list.child(
                div()
                    .id(("remote-device", index))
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
                            .child(format!("{} · {paired}", device.name)),
                    )
                    .child(
                        self.button(("remote-remove", index), tr("Remove"), true)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                forget.revoke(&id);
                                save(forget.clone(), cx);
                                cx.notify();
                            })),
                    ),
            );
        }
        if !devices.is_empty() {
            let all = store.clone();
            list = list.child(
                self.button("remote-remove-all", tr("Remove all phones"), true)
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
