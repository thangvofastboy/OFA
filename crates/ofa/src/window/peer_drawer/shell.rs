//! Rendering shell for the Remote PC drawer: header, peer picker, section
//! tabs, status banners, and confirmation modal overlay. Every element reads
//! strictly from prepared `PeerDrawer` state with no blocking I/O.
use super::{DRAWER_WIDTH, PeerDrawer, PeerSection, SLIDE, WriteOutcome};
use crate::{
    HerdrWindow,
    config::{Theme, corners},
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};

/// A bordered drawer button. While `enabled` is false (a write runs) it dims
/// and takes no hover; its handler refuses too.
pub(super) fn button(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    theme: &Theme,
    enabled: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(8.))
        .py(px(3.))
        .rounded(px(corners::control()))
        .border_1()
        .border_color(rgb(theme.active))
        .text_xs()
        .map(|button| {
            if enabled {
                button
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme.hover())))
            } else {
                button.opacity(0.5)
            }
        })
        .child(label)
}

/// A drawer button filled with `fill`, for the action a panel leads with.
pub(super) fn filled_button(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    theme: &Theme,
    fill: u32,
    enabled: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(8.))
        .py(px(3.))
        .rounded(px(corners::control()))
        .bg(rgb(fill))
        .text_color(rgb(theme.text_on(fill)))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .map(|button| {
            if enabled {
                button.cursor_pointer().hover(|style| style.opacity(0.85))
            } else {
                button.opacity(0.5)
            }
        })
        .child(label)
}

/// A selectable chip: a peer, a section or a target pane.
pub(super) fn chip(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    theme: &Theme,
    active: bool,
    enabled: bool,
) -> Stateful<Div> {
    button(id, label, theme, enabled)
        .px(px(10.))
        .py(px(4.))
        .border_color(rgb(if active {
            theme.primary()
        } else {
            theme.active
        }))
        .bg(rgb(if active { theme.active } else { theme.surface }))
}

/// A muted one-line note in a panel.
pub(super) fn note(text: impl IntoElement, theme: &Theme) -> Div {
    div().text_xs().text_color(rgb(theme.muted)).child(text)
}

impl HerdrWindow {
    /// Renders the Remote PC drawer strictly from prepared state, or `None`
    /// while closed. Drawn inside its cached view (`cached.rs`).
    pub(super) fn render_peer_drawer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let drawer = self.peer_drawer.as_ref()?;
        let theme = &self.theme;
        let enabled = !drawer.writing();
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
        let refresh = button("peer-drawer-refresh", tr("Refresh"), theme, enabled)
            .debug_selector(|| "peer-drawer-refresh".into())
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
                .relative()
                .size_full()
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
        let enabled = !drawer.writing();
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
                row.child(note(tr("No paired computers yet."), theme))
            })
            .children(
                drawer
                    .peers
                    .iter()
                    .zip(&drawer.peer_labels)
                    .enumerate()
                    .map(|(idx, (peer, label))| {
                        let is_selected = selected == Some(peer.host.as_str());
                        chip(
                            ("peer-chip", idx),
                            label.clone(),
                            theme,
                            is_selected,
                            enabled,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let host = this
                                .peer_drawer
                                .as_ref()
                                .and_then(|drawer| drawer.peers.get(idx))
                                .map(|peer| peer.host.clone());
                            if let Some(host) = host {
                                this.select_peer_host(host, cx);
                            }
                        }))
                    }),
            )
    }

    fn render_peer_sections(&self, drawer: &PeerDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let enabled = !drawer.writing();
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
                    .map(|tab| {
                        if enabled {
                            tab.cursor_pointer()
                                .hover(|style| style.bg(rgb(theme.hover())))
                        } else {
                            tab.opacity(0.5)
                        }
                    })
                    .child(tr(section.label()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_peer_section(section, cx);
                    }))
            }))
    }

    fn render_peer_body(&self, drawer: &PeerDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let mut col = div().flex().flex_col().gap(px(8.));
        let banner = |selector: &'static str, border: u32, text: String| {
            div()
                .debug_selector(move || selector.into())
                .px(px(10.))
                .py(px(6.))
                .rounded(px(corners::control()))
                .border_1()
                .border_color(rgb(border))
                .text_xs()
                .child(text)
        };
        if let Some(text) = drawer.write_text() {
            col = col.child(banner("peer-drawer-write", theme.primary(), text));
        }
        match &drawer.write_outcome {
            Some(WriteOutcome::Done(text)) => {
                col = col.child(banner("peer-drawer-notice", theme.active, text.clone()));
            }
            Some(WriteOutcome::Failed(text)) => {
                col = col.child(banner(
                    "peer-drawer-write-failed",
                    theme.danger(),
                    text.clone(),
                ));
            }
            None => {}
        }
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
            col = col.child(banner("peer-drawer-error", theme.danger(), error.clone()));
        }
        if drawer.selected_peer().is_none() {
            return col.child(note(
                tr("Pair a computer in its device menu under Remote PC… to control it here."),
                theme,
            ));
        }
        // Empty states would claim there is nothing while the first fetch
        // runs or after it failed.
        if !drawer.loaded.contains(&drawer.section) {
            if drawer.loading {
                return col;
            }
            if drawer.error.is_some() {
                return col.child(
                    note(tr("Nothing loaded yet. Press Refresh to try again."), theme)
                        .debug_selector(|| "peer-drawer-unloaded".into()),
                );
            }
        } else if drawer.stale {
            col = col.child(
                div()
                    .debug_selector(|| "peer-drawer-stale".into())
                    .text_xs()
                    .text_color(rgb(theme.warning()))
                    .child(tr(
                        "The last refresh failed; this is what was loaded before it.",
                    )),
            );
        }
        match drawer.section {
            PeerSection::Status => col.child(self.render_peer_status(drawer, cx)),
            PeerSection::Tasks => col.child(self.render_peer_tasks(drawer, cx)),
            PeerSection::Cleanup => col.child(self.render_peer_cleanup(drawer, cx)),
            PeerSection::Claude => col.child(self.render_peer_claude(drawer, cx)),
        }
    }

    fn render_peer_drawer_confirm(
        &self,
        drawer: &PeerDrawer,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let confirm = drawer.pending_confirm.as_ref()?;
        let theme = &self.theme;
        let accent = if confirm.danger() {
            theme.danger()
        } else {
            theme.primary()
        };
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
                        .w_full()
                        .max_w(px(360.))
                        .mx(px(12.))
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .p(px(14.))
                        .rounded(px(corners::control()))
                        .bg(rgb(theme.surface))
                        .border_1()
                        .border_color(rgb(accent))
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
                        .children(confirm.warning.as_ref().map(|warning| {
                            div()
                                .debug_selector(|| "peer-drawer-confirm-warning".into())
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(theme.danger()))
                                .child(warning.clone())
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .justify_end()
                                .gap(px(8.))
                                .child(
                                    button(
                                        "peer-confirm-cancel",
                                        confirm.cancel_label,
                                        theme,
                                        true,
                                    )
                                    .px(px(10.))
                                    .py(px(4.))
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            if let Some(drawer) = &mut this.peer_drawer {
                                                drawer.cancel_confirm();
                                                cx.notify();
                                            }
                                        },
                                    )),
                                )
                                .child(
                                    // Click-only on purpose: no hover cue on the
                                    // button that acts.
                                    div()
                                        .id("peer-confirm-ok")
                                        .px(px(10.))
                                        .py(px(4.))
                                        .rounded(px(corners::control()))
                                        .bg(rgb(accent))
                                        .text_color(rgb(theme.text_on(accent)))
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .cursor_pointer()
                                        .child(confirm.confirm_label)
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
