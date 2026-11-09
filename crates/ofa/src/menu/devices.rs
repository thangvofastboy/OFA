//! The sidebar's device footer and the device picker that scopes the sidebar
//! to one device or opens the Add Device dialog. Device scope is presentation
//! state; connection ownership stays in `endpoint`.
mod activity_card;
mod add_device;
pub(crate) use add_device::enter;
mod discover;
mod host_key;
mod host_menu;
mod local_network;
pub(super) mod rail;
mod setup;
mod wsl;

pub(super) use add_device::Setup;
pub(crate) use host_menu::HostMenu;
pub(super) use wsl::WslSetup;

use super::{Page, colors};
use crate::i18n::{tr, trf};
use crate::{Command, HerdrWindow};
use gpui::{prelude::*, *};
use herdr_client::ConnectTarget;
use rail::add_device_offer;

pub(super) const MENU_GAP: f32 = 12.;
pub(super) const MENU_WIDTH: f32 = 280.;

/// How tall an anchored list above the sidebar footer may be, measured from the
/// origin of the button that opened it. The device picker and the session list
/// clamp at the same place, so neither grows over the terminal.
pub(super) fn list_height(anchor_y: Pixels) -> Pixels {
    room_above(anchor_y).max(px(48.)).min(px(420.))
}

/// The device picker's list: the same cap, less the room the activity card
/// above it takes when the window is too short for both.
fn device_list_height(anchor_y: Pixels) -> Pixels {
    (room_above(anchor_y) - px(activity_card::ROOM))
        .max(px(48.))
        .min(px(420.))
}

fn room_above(anchor_y: Pixels) -> Pixels {
    let chrome = crate::titlebar::HEIGHT
        + crate::worktree_banner::reserved(env!("OFA_BUILD_WORKTREE") == "1");
    anchor_y - px(chrome + MENU_GAP + super::MENU_MARGIN + 12.)
}

struct SettingsHint {
    text: SharedString,
    edge: u32,
    foreground: u32,
    surface: u32,
}

impl Render for SettingsHint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.))
            .py(px(4.))
            // A tooltip keeps the popup's edge and lift but a tight radius.
            .rounded(px(crate::config::corners::control()))
            .border_1()
            .border_color(rgb(self.edge))
            .shadow(crate::popup_style::shadow())
            .text_size(px(12.))
            .text_color(rgb(self.foreground))
            .bg(rgb(self.surface))
            .child(self.text.clone())
    }
}

impl HerdrWindow {
    pub(crate) fn device_visible(&self, id: &str) -> bool {
        self.device_filter
            .as_deref()
            .is_none_or(|filter| filter == id)
    }

    pub(crate) fn device_setup_unavailable(&self) -> Option<&'static str> {
        match &self.endpoints[0].connection.target {
            ConnectTarget::Socket(_) => {
                Some(tr("Device setup is unavailable with an explicit socket."))
            }
            ConnectTarget::Session {
                development: true, ..
            } => Some(tr(
                "Device setup is unavailable with a development catalog.",
            )),
            _ => None,
        }
    }

    /// Why saved SSH devices cannot be added or edited here. Windows saves WSL
    /// distributions instead; its client has no SSH bridge.
    pub(super) fn ssh_setup_unavailable(&self) -> Option<&'static str> {
        self.device_setup_unavailable()
            .or_else(|| cfg!(windows).then(|| tr("Saved SSH devices are unavailable on Windows.")))
    }

    /// Whether the sidebar draws the device footer, per `[sidebar]
    /// device_footer`.
    pub(crate) fn device_footer_shown(&self) -> bool {
        self.config
            .sidebar_style
            .device_footer
            .shown(self.endpoints.len())
    }

    /// Where the Sessions list opens while the footer is hidden: the sidebar's
    /// bottom-left corner, where the footer's button would sit.
    pub(crate) fn render_sessions_anchor(&self) -> impl IntoElement {
        let anchor = self.sessions_anchor.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, _, _| {
                anchor.set(point(bounds.left() + px(8.), bounds.bottom()));
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }

    pub(crate) fn render_device_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let button_bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let painted_bounds = button_bounds.clone();
        // The window owns this cell, so the shortcut and the click anchor the
        // list in the same place and it outlives this frame's rebuild.
        let painted_sessions = self.sessions_anchor.clone();
        let hint: SharedString = self
            .config
            .keybindings
            .shortcuts(Command::Settings)
            .next()
            .map_or_else(
                || tr("Settings").to_owned(),
                |shortcut| trf("Settings ({})", &[&shortcut]),
            )
            .into();
        let foreground = self.theme.foreground;
        let surface = self.theme.surface;
        let edge = crate::popup_style::hairline(&self.theme);
        let label = self
            .device_filter
            .as_ref()
            .and_then(|id| self.endpoints.iter().find(|endpoint| &endpoint.id == id))
            .map_or(tr("All Devices"), |endpoint| endpoint.label.as_str());
        let connected = self.endpoints.iter().any(|endpoint| {
            self.device_visible(&endpoint.id) && endpoint.live.status.is_connected()
        });
        div()
            .id("device-footer")
            .debug_selector(|| "device-footer".into())
            .h(px(crate::sidebar::DEVICE_FOOTER_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .border_t_1()
            .border_color(rgb(self.theme.active))
            .child(
                div()
                    .id("device-picker")
                    .relative()
                    .debug_selector(|| "device-picker".into())
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .p(px(6.))
                    .rounded(px(crate::config::corners::control()))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(self.theme.active)))
                    .child(
                        div().relative().flex_none().child(
                            svg()
                                .path("icons/devices.svg")
                                .size(px(16.))
                                .text_color(rgb(crate::icons::tint_for(
                                    "icons/devices.svg",
                                    self.theme.foreground,
                                ))),
                        ),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(label.to_owned()))
                    .child(
                        div()
                            .size(px(6.))
                            .flex_none()
                            .rounded_full()
                            .bg(rgb(if connected {
                                colors::online(&self.theme)
                            } else {
                                self.theme.muted
                            })),
                    )
                    .child(
                        svg()
                            .path("icons/chevron-up.svg")
                            .size(px(12.))
                            .flex_none()
                            .text_color(rgb(crate::icons::tint_for(
                                "icons/chevron-up.svg",
                                self.theme.muted,
                            ))),
                    )
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, _, _| {
                                painted_bounds.set(bounds);
                            },
                        )
                        .absolute()
                        .inset_0()
                        .size_full(),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        if this.open_menu(window, cx) {
                            // Anchor to the control, not the pointer: every click
                            // position leaves the same clear gap above the button.
                            this.menu.anchor = button_bounds.get().origin;
                            this.menu.page = Some(Page::Devices);
                            this.menu.selected = Some(0);
                        }
                    })),
            )
            .child(
                div()
                    .id("device-sessions")
                    .relative()
                    .debug_selector(|| "device-sessions".into())
                    .size(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::config::corners::control()))
                    .cursor_pointer()
                    .tooltip(move |_, cx| {
                        cx.new(|_| SettingsHint {
                            text: tr("Sessions").into(),
                            edge,
                            foreground,
                            surface,
                        })
                        .into()
                    })
                    .hover(|s| s.bg(rgb(self.theme.active)))
                    .child(
                        svg()
                            .path("icons/sessions.svg")
                            .size(px(18.))
                            .text_color(rgb(crate::icons::tint_for(
                                "icons/sessions.svg",
                                self.theme.foreground,
                            ))),
                    )
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, _, _| {
                                painted_sessions.set(bounds.origin);
                            },
                        )
                        .absolute()
                        .inset_0()
                        .size_full(),
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_sessions(this.sessions_anchor.get(), window, cx);
                    })),
            )
            .child(
                div()
                    .id("device-settings")
                    .debug_selector(|| "device-settings".into())
                    .size(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::config::corners::control()))
                    .cursor_pointer()
                    .tooltip(move |_, cx| {
                        cx.new(|_| SettingsHint {
                            text: hint.clone(),
                            edge,
                            foreground,
                            surface,
                        })
                        .into()
                    })
                    .hover(|s| s.bg(rgb(self.theme.active)))
                    .child(
                        svg()
                            .path("icons/settings.svg")
                            .size(px(18.))
                            .text_color(rgb(crate::icons::tint_for(
                                "icons/settings.svg",
                                self.theme.foreground,
                            ))),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.command(Command::Settings, window, cx);
                    })),
            )
    }

    pub(super) fn render_devices(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let connected = self
            .endpoints
            .iter()
            .filter(|e| e.live.status.is_connected())
            .count();
        let count = self.endpoints.len();
        let mut rows = vec![(
            tr("All Devices").to_owned(),
            if count == 1 {
                trf("{} device · {} connected", &[&count, &connected])
            } else {
                trf("{} devices · {} connected", &[&count, &connected])
            },
            self.device_filter.is_none(),
            true,
        )];
        rows.extend(self.endpoints.iter().map(|endpoint| {
            let detail = match &endpoint.connection.target {
                ConnectTarget::Ssh { target, session } => format!("{target} · {session}"),
                ConnectTarget::Wsl { distro, session } => format!("WSL {distro} · {session}"),
                ConnectTarget::Socket(path) => path.display().to_string(),
                ConnectTarget::Session { name, .. } => trf("This device · {}", &[name]),
                ConnectTarget::Local => tr("This device").into(),
            };
            (
                endpoint.label.clone(),
                format!("{detail} · {}", endpoint.status()),
                self.device_filter.as_ref() == Some(&endpoint.id),
                endpoint.enabled,
            )
        }));
        rows.push((
            tr("Add Device…").into(),
            self.device_setup_unavailable()
                .unwrap_or_else(add_device_offer)
                .into(),
            false,
            self.device_setup_unavailable().is_none(),
        ));
        let mut view = div()
            .id("devices-list")
            .max_h(device_list_height(self.menu.anchor.y))
            .overflow_y_scroll()
            .track_scroll(&self.menu.devices_scroll)
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .p(px(8.))
                    .text_color(rgb(self.theme.muted))
                    .child(tr("DEVICES")),
            );
        for (index, (label, detail, checked, enabled)) in rows.into_iter().enumerate() {
            let endpoint = index.checked_sub(1).and_then(|i| self.endpoints.get(i));
            view = view.child(
                div()
                    .id(("device-row", index))
                    .debug_selector(move || format!("device-row-{index}"))
                    .p(px(8.))
                    .rounded(px(crate::config::corners::control()))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(self.menu.selected == Some(index), |s| {
                        s.bg(rgb(self.theme.active))
                    })
                    // The current scope is highlighted as the session list marks
                    // its current session, rather than with a trailing check.
                    .when(checked, |s| s.bg(rgb(self.theme.primary_wash())))
                    .when(enabled, |s| s.cursor_pointer())
                    .text_color(rgb(if enabled {
                        self.theme.foreground
                    } else {
                        self.theme.muted
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .when(index == 0, |row| {
                                        row.child(
                                            svg()
                                                .path("icons/devices.svg")
                                                .size(px(16.))
                                                .flex_none()
                                                .text_color(rgb(crate::icons::tint_for(
                                                    "icons/devices.svg",
                                                    self.theme.foreground,
                                                ))),
                                        )
                                    })
                                    .when(index > self.endpoints.len(), |row| {
                                        row.child(
                                            svg()
                                                .path("icons/plus.svg")
                                                .size(px(16.))
                                                .flex_none()
                                                .text_color(rgb(crate::icons::tint_for(
                                                    "icons/plus.svg",
                                                    if enabled {
                                                        self.theme.foreground
                                                    } else {
                                                        self.theme.muted
                                                    },
                                                ))),
                                        )
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .when(checked, |label| {
                                                label
                                                    .debug_selector(move || {
                                                        format!("device-current-{index}")
                                                    })
                                                    .font_weight(FontWeight::SEMIBOLD)
                                            })
                                            .child(label),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(self.config.ui.size * 0.85))
                                    .text_color(rgb(self.theme.muted))
                                    .child(detail),
                            ),
                    )
                    .when_some(endpoint, |row, endpoint| {
                        row.child(
                            div()
                                .debug_selector(move || format!("device-dot-{index}"))
                                .size(px(7.))
                                .flex_none()
                                .rounded_full()
                                .bg(rgb(if endpoint.live.status.is_connected() {
                                    colors::online(&self.theme)
                                } else {
                                    self.theme.muted
                                })),
                        )
                    })
                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                        if *hovered {
                            this.menu.selected = Some(index);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose_device(index, window, cx);
                    })),
            );
        }
        // The card stays put above the list, which scrolls on its own.
        div()
            .flex()
            .flex_col()
            .child(self.render_activity_card(cx))
            .child(view)
    }

    /// Shared by the picker and overview, including isolated-window guards.
    pub(crate) fn open_device_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(reason) = self.device_setup_unavailable() {
            tracing::info!(category = "device_setup", reason, "Add Device unavailable");
            return;
        }
        tracing::info!(category = "device_setup", "Opening Add Device");
        if cfg!(windows) {
            self.open_add_wsl(window, cx);
        } else {
            self.open_add_device(window, cx);
        }
        cx.notify();
    }

    fn choose_device(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index > self.endpoints.len() + 1 {
            return;
        }
        if index == self.endpoints.len() + 1 {
            self.open_device_setup(window, cx);
        } else {
            let filter = if index == 0 {
                None
            } else {
                let Some(endpoint) = self.endpoints.get(index - 1).filter(|e| e.enabled) else {
                    return;
                };
                Some(endpoint.id.clone())
            };
            self.dismiss_menu(window, cx);
            if let Some(id) = &filter
                && !self.select_endpoint(id, cx)
            {
                return;
            }
            self.device_filter = filter;
            for scroll in &self.sidebar_scroll {
                scroll.set_offset(Point::default());
            }
            for revealed in &self.sidebar_revealed {
                revealed.set(None);
            }
            // The row a reveal left for the next frame is in the old list.
            self.sidebar_pin_reveal.set(None);
        }
        cx.notify();
    }

    pub(super) fn devices_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.menu.page == Some(Page::AddDevice) {
            if !self.add_device_key(event, window, cx) {
                return;
            }
        } else {
            let key = event.keystroke.key.as_str();
            let count = self.endpoints.len() + 2;
            match key {
                "up" | "down" => {
                    let index = self.menu.selected.unwrap_or(0).min(count - 1);
                    self.menu.selected =
                        Some((index + if key == "up" { count - 1 } else { 1 }) % count);
                    if let Some(index) = self.menu.selected {
                        self.menu.devices_scroll.scroll_to_item(index + 1);
                    }
                    cx.notify();
                }
                "enter" => self.choose_device(self.menu.selected.unwrap_or(0), window, cx),
                "escape" => self.dismiss_menu(window, cx),
                _ => {}
            }
        }
        cx.stop_propagation();
        window.prevent_default();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
