//! Rendering shell for the Remote PC drawer: header, peer picker, section
//! tabs, status banners, and confirmation modal overlay. Every element reads
//! strictly from prepared `PeerDrawer` state with no blocking I/O.
use super::{DRAWER_WIDTH, PeerDrawer, PeerSection, SLIDE};
use crate::{
    HerdrWindow,
    config::corners,
    i18n::{tr, trf},
    remote::peer::source,
};
use gpui::{prelude::*, *};

impl HerdrWindow {
    /// Renders the Remote PC drawer strictly from prepared state, or `None`
    /// while closed.
    pub(in crate::window) fn render_peer_drawer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let drawer = self.peer_drawer.as_ref()?;
        let theme = &self.theme;
        let close = div()
            .id("peer-drawer-close")
            .debug_selector(|| "peer-drawer-close".into())
            .flex()
            .items_center()
            .justify_center()
            .size(px(32.))
            .rounded(px(corners::control()))
            .cursor_pointer()
            .tooltip(self.hint(tr("Close")))
            .hover(|style| style.bg(rgb(theme.hover())))
            .child(
                svg()
                    .path("icons/x.svg")
                    .size(px(14.))
                    .text_color(rgb(crate::icons::tint_for("icons/x.svg", theme.subtext()))),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_peer_drawer(cx);
            }));
        let refresh = div()
            .id("peer-drawer-refresh")
            .debug_selector(|| "peer-drawer-refresh".into())
            .px(px(8.))
            .py(px(4.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .text_xs()
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme.hover())))
            .child(tr("Refresh"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.refresh_peer_drawer(cx);
            }));

        let panel = div()
            .id("peer-drawer")
            .debug_selector(|| "peer-drawer".into())
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(relative(DRAWER_WIDTH))
            .flex()
            .flex_col()
            .bg(rgb(theme.surface))
            .text_color(rgb(theme.foreground))
            .text_sm()
            .border_l_1()
            .border_color(rgb(crate::popup_style::hairline(theme)))
            .shadow(crate::popup_style::shadow())
            .occlude()
            .when_some(drawer.focus.as_ref(), |panel, focus| {
                let focus = focus.clone();
                let escape_focus = focus.clone();
                panel
                    .track_focus(&focus)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |_, _, window, cx| window.focus(&focus, cx)),
                    )
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape"
                            && !event.keystroke.modifiers.modified()
                            && escape_focus.is_focused(window)
                        {
                            cx.stop_propagation();
                            this.peer_drawer_escape(window, cx);
                        }
                    }))
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(6.))
                    .border_b_1()
                    .border_color(rgb(theme.active))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr("Remote PC")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(refresh)
                            .child(close),
                    ),
            )
            .child(self.render_peer_picker(drawer, cx))
            .child(self.render_peer_sections(drawer, cx))
            .child(
                div()
                    .id("peer-drawer-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(12.))
                    .py(px(10.))
                    .child(self.render_peer_body(drawer, cx)),
            )
            .children(self.render_peer_drawer_confirm(drawer, cx))
            .with_animation(
                "peer-drawer-slide",
                Animation::new(SLIDE).with_easing(ease_out_quint()),
                move |panel, delta| panel.right(relative(-DRAWER_WIDTH * (1. - delta))),
            );

        Some(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right(px(self.right_bar_width()))
                .child(
                    div()
                        .id("peer-drawer-scrim")
                        .debug_selector(|| "peer-drawer-scrim".into())
                        .absolute()
                        .size_full()
                        .bg(hsla(0., 0., 0., 0.32))
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                )
                .child(panel)
                .into_any_element(),
        )
    }

    fn render_peer_picker(&self, drawer: &PeerDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let selected = drawer.selected_host.as_deref();
        div()
            .debug_selector(|| "peer-drawer-picker".into())
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .py(px(8.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .when(drawer.peers.is_empty(), |row| {
                row.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(tr("No paired computers yet.")),
                )
            })
            .children(drawer.peers.iter().enumerate().map(|(idx, peer)| {
                let is_selected = selected == Some(peer.host.as_str());
                let host = peer.host.clone();
                let label = source::sanitize_text(&peer.name, 48);
                div()
                    .id(("peer-chip", idx))
                    .px(px(10.))
                    .py(px(4.))
                    .rounded(px(corners::control()))
                    .border_1()
                    .border_color(rgb(if is_selected {
                        theme.primary()
                    } else {
                        theme.active
                    }))
                    .bg(rgb(if is_selected {
                        theme.active
                    } else {
                        theme.surface
                    }))
                    .text_xs()
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme.hover())))
                    .child(if label.is_empty() {
                        source::sanitize_text(&peer.host, 48)
                    } else {
                        label
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_peer_host(host.clone(), cx);
                    }))
            }))
    }

    fn render_peer_sections(&self, drawer: &PeerDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        div()
            .debug_selector(|| "peer-drawer-sections".into())
            .flex()
            .items_center()
            .gap(px(4.))
            .px(px(12.))
            .py(px(6.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .children(PeerSection::ALL.iter().copied().map(|section| {
                let active = drawer.section == section;
                let id = format!("peer-section-{}", section.id());
                div()
                    .id(SharedString::from(id.clone()))
                    .debug_selector(move || id.clone())
                    .px(px(10.))
                    .py(px(4.))
                    .rounded(px(corners::control()))
                    .bg(rgb(if active { theme.active } else { theme.surface }))
                    .text_xs()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if active {
                        theme.foreground
                    } else {
                        theme.subtext()
                    }))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme.hover())))
                    .child(tr(section.label()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_peer_section(section, cx);
                    }))
            }))
    }

    fn render_peer_body(&self, drawer: &PeerDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let mut col = div().flex().flex_col().gap(px(8.));
        if drawer.loading {
            col = col.child(
                div()
                    .debug_selector(|| "peer-drawer-loading".into())
                    .text_xs()
                    .text_color(rgb(theme.subtext()))
                    .child(tr("Loading…")),
            );
        }
        if let Some(error) = &drawer.error {
            col = col.child(
                div()
                    .debug_selector(|| "peer-drawer-error".into())
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(corners::control()))
                    .border_1()
                    .border_color(rgb(theme.danger()))
                    .text_xs()
                    .child(error.clone()),
            );
        }
        if let Some(notice) = &drawer.notice {
            col = col.child(
                div()
                    .debug_selector(|| "peer-drawer-notice".into())
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(corners::control()))
                    .border_1()
                    .border_color(rgb(theme.active))
                    .text_xs()
                    .child(notice.clone()),
            );
        }
        if drawer.selected_peer().is_none() {
            return col.child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.muted))
                    .child(tr(
                        "Pair a computer in its device menu under Remote PC… to control it here.",
                    )),
            );
        }
        if drawer.section == PeerSection::Tasks {
            return col.child(self.render_peer_tasks(drawer, cx));
        }
        let summary = match drawer.section {
            PeerSection::Status => drawer.snapshot.health.as_ref().map(|health| {
                let state = if health.login_waiting {
                    tr("Waiting for login")
                } else if health.ok {
                    tr("Online")
                } else {
                    tr("Unavailable")
                };
                format!("{} — {}", health.host, state)
            }),
            PeerSection::Tasks => None,
            PeerSection::Cleanup => drawer
                .snapshot
                .cleanup
                .as_ref()
                .map(|cleanup| trf("{} items", &[&cleanup.items.len()])),
            PeerSection::Claude => (!drawer.snapshot.claude_commands.is_empty())
                .then(|| trf("{} commands", &[&drawer.snapshot.claude_commands.len()])),
        };
        col.child(
            div()
                .debug_selector(|| "peer-drawer-section-summary".into())
                .text_xs()
                .text_color(rgb(theme.subtext()))
                .child(summary.unwrap_or_else(|| tr("No data yet.").to_owned())),
        )
    }

    fn render_peer_drawer_confirm(
        &self,
        drawer: &PeerDrawer,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let confirm = drawer.pending_confirm.as_ref()?;
        let theme = &self.theme;
        Some(
            div()
                .id("peer-drawer-confirm")
                .debug_selector(|| "peer-drawer-confirm".into())
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., 0.45))
                .occlude()
                .child(
                    div()
                        .w(px(360.))
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .p(px(14.))
                        .rounded(px(corners::control()))
                        .bg(rgb(theme.surface))
                        .border_1()
                        .border_color(rgb(theme.primary()))
                        .shadow(crate::popup_style::shadow())
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(trf("Confirm on {}?", &[&confirm.host])),
                        )
                        .child(div().text_xs().child(confirm.title.clone()))
                        .child(
                            div()
                                .debug_selector(|| "peer-drawer-confirm-detail".into())
                                .px(px(8.))
                                .py(px(6.))
                                .rounded(px(corners::control()))
                                .bg(rgb(theme.background))
                                .text_xs()
                                .child(confirm.detail.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .id("peer-confirm-cancel")
                                        .px(px(10.))
                                        .py(px(4.))
                                        .rounded(px(corners::control()))
                                        .border_1()
                                        .border_color(rgb(theme.active))
                                        .text_xs()
                                        .cursor_pointer()
                                        .child(tr("Cancel"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(drawer) = &mut this.peer_drawer {
                                                drawer.cancel_confirm();
                                                cx.notify();
                                            }
                                        })),
                                )
                                .child(
                                    div()
                                        .id("peer-confirm-ok")
                                        .px(px(10.))
                                        .py(px(4.))
                                        .rounded(px(corners::control()))
                                        .bg(rgb(theme.primary()))
                                        .text_color(rgb(theme.text_on(theme.primary())))
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .cursor_pointer()
                                        .child(tr("Confirm"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.confirm_peer_action(cx);
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}
