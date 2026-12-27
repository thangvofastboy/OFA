//! Draws the drawer: its panel and header, the body under it, and each
//! group of the scan's report with its lines.
use super::{
    CleanupDrawer, HerdrWindow, SLIDE, Scan, ScanOrigin, ai::AiPickState, pick::Listing, rows,
};
use crate::{
    config::{RightBarItem, corners},
    i18n::{tr, trf},
    window::right_bar::drawer_width,
};
use gpui::{prelude::*, *};
use std::sync::PoisonError;

impl HerdrWindow {
    fn render_cleanup_group(
        &self,
        group: &rows::Group,
        listing: &Listing,
        ai_pick: Option<&AiPickState>,
        collapsed: bool,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let accent: Hsla = crate::menu::accent(theme).into();
        let (kind, id) = (group.kind, group.kind.id());
        let (chosen_in_group, total_in_group) = listing.group_chosen_counts(kind);
        let chevron = if collapsed {
            "icons/chevron-right.svg"
        } else {
            "icons/chevron-down.svg"
        };
        let header = div()
            .id((id, 1_usize))
            .debug_selector(move || kind.header_id().into())
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .py(px(8.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme.hover())))
            .child(
                svg()
                    .path(chevron)
                    .size(px(12.))
                    .flex_none()
                    .text_color(rgb(crate::icons::tint_for(chevron, theme.subtext()))),
            )
            .when(listing.has_items(kind), |row| {
                let selector = format!("{id}-check");
                row.child(
                    div()
                        .id((id, 2_usize))
                        .debug_selector(move || selector.clone())
                        .opacity(if locked { 0.5 } else { 1. })
                        .child(crate::toggles::checkbox(
                            theme,
                            14.,
                            listing.group_ticked(kind),
                        ))
                        // Not a click on the header, which folds the group.
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_cleanup_group_ticks(kind, cx);
                            }),
                        ),
                )
            })
            .child(self.render_cleanup_swatch(kind))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(group.title()),
            )
            .when(total_in_group > 0, |row| {
                row.child(
                    div()
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(corners::control()))
                        .bg(rgb(theme.active))
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(format!("{chosen_in_group}/{total_in_group}")),
                )
            })
            .when_some(group.total, |row, total| {
                row.child(
                    div()
                        .debug_selector(move || format!("{id}-total"))
                        .text_color(rgb(theme.subtext()))
                        .child(total.text()),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_cleanup_group(kind, cx)));
        let note = |text: String| {
            div()
                .px(px(12.))
                .pb(px(6.))
                .text_xs()
                .text_color(rgb(theme.muted))
                .child(text)
        };
        let (shown, hidden) = group.shown(locked);
        let lines = shown.iter().enumerate().map(|(position, line)| {
            let mark = line.item.map(|item| (item, listing.is_ticked(item)));
            let ai_picked = line
                .item
                .is_some_and(|item| ai_pick.is_some_and(|state| state.picks(item)));
            div()
                .id((id, 10 + position))
                .flex()
                .items_start()
                .gap(px(8.))
                .px(px(12.))
                .pl(px(30.))
                .py(px(4.))
                .when_some(mark.filter(|_| !locked), |row, (item, _)| {
                    row.cursor_pointer()
                        .hover(|style| style.bg(rgb(theme.hover())))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_cleanup_item(item, cx);
                        }))
                })
                .child(match mark {
                    Some((item, ticked)) => div()
                        .debug_selector(move || format!("cleanup-check-{item}"))
                        .opacity(if locked { 0.5 } else { 1. })
                        .child(crate::toggles::checkbox(theme, 14., ticked)),
                    None => div().size(px(14.)).flex_none(),
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(div().min_w_0().truncate().child(line.label.clone()))
                                .when(ai_picked, |row| {
                                    row.child(
                                        div().flex_none().size(px(6.)).rounded_full().bg(accent),
                                    )
                                })
                                .when(line.lock, |row| {
                                    row.child(
                                        svg()
                                            .path("icons/lock.svg")
                                            .debug_selector(|| "cleanup-lock-badge".into())
                                            .size(px(11.))
                                            .flex_none()
                                            .text_color(rgb(crate::icons::tint_for(
                                                "icons/lock.svg",
                                                theme.muted,
                                            ))),
                                    )
                                })
                                .when(line.open, |row| {
                                    row.child(
                                        div()
                                            .debug_selector(|| "cleanup-open-mark".into())
                                            .flex_none()
                                            .px(px(6.))
                                            .rounded(px(corners::control()))
                                            .bg(rgb(theme.active))
                                            .text_xs()
                                            .child(tr("Open in a pane")),
                                    )
                                }),
                        )
                        .when_some(line.reason.clone(), |col, reason| {
                            col.child(div().text_xs().text_color(rgb(theme.muted)).child(reason))
                        }),
                )
                .when_some(line.size.clone(), |row, size| {
                    row.child(
                        div()
                            .flex_none()
                            .text_color(rgb(theme.subtext()))
                            .child(size),
                    )
                })
        });
        let empty = group.lines.is_empty() && group.notes.is_empty();
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(rgb(theme.active))
            .child(header)
            .when(!collapsed, |col| {
                col.children(lines)
                    .when(hidden + group.more > 0, |col| {
                        col.child(
                            note(trf("{} more not shown", &[&(hidden + group.more)]))
                                .debug_selector(move || format!("{id}-more")),
                        )
                    })
                    .children(group.notes.iter().cloned().map(note))
                    .when(empty, |col| {
                        col.child(note(tr("Nothing to clean up.").to_owned()))
                    })
            })
    }

    fn render_cleanup_body(&self, drawer: &CleanupDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let body = div()
            .flex()
            .flex_col()
            .when_some(drawer.summary.as_ref(), |col, summary| {
                col.child(self.render_cleanup_summary(summary))
            })
            .when_some(drawer.notice.as_ref(), |col, notice| {
                col.child(
                    div()
                        .debug_selector(|| "cleanup-notice".into())
                        .px(px(12.))
                        .py(px(6.))
                        .text_color(crate::menu::danger(theme))
                        .child(notice.failure.text()),
                )
            })
            .when_some(drawer.auto_note.as_ref(), |col, note| {
                let color = if note.is_problem() {
                    crate::menu::danger(theme)
                } else {
                    rgb(theme.muted)
                };
                col.child(
                    div()
                        .debug_selector(|| "cleanup-auto-note".into())
                        .px(px(12.))
                        .py(px(6.))
                        .text_color(color)
                        .child(note.text()),
                )
            })
            .children(self.render_cleanup_phone_refused(drawer));
        match &drawer.scan {
            Scan::Running { progress, .. } => {
                let step = *progress.lock().unwrap_or_else(PoisonError::into_inner);
                let (label, fraction) = rows::scanning(step);
                body.child(self.render_cleanup_progress(label, fraction))
            }
            Scan::Failed(failure) => body.child(
                div()
                    .debug_selector(|| "cleanup-failure".into())
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.))
                    .p(px(12.))
                    .text_color(crate::menu::danger(theme))
                    .child(failure.text())
                    // Scanning again off this machine's own session fails the same way.
                    .when(failure.rescans(), |col| {
                        col.child(
                            div()
                                .id("cleanup-scan-again")
                                .debug_selector(|| "cleanup-scan-again".into())
                                .px(px(12.))
                                .py(px(6.))
                                .rounded(px(corners::control()))
                                .border_1()
                                .border_color(rgb(theme.active))
                                .text_color(rgb(theme.foreground))
                                .cursor_pointer()
                                .hover(|style| style.bg(rgb(theme.hover())))
                                .child(tr("Scan again"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.scan_cleanup(ScanOrigin::User, window, cx);
                                })),
                        )
                    }),
            ),
            Scan::Done(listing) => body
                .child(self.render_cleanup_hero(drawer, listing, cx))
                .child(
                    div()
                        .px(px(12.))
                        .py(px(6.))
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .child(tr(
                            "Tick what to delete. Containers, volumes and anything in an open checkout start unticked.",
                        )),
                )
                .when_some(listing.device(), |col, shown| {
                    col.child(self.render_cleanup_device(shown))
                })
                .when_some(drawer.removal.as_ref(), |col, removal| {
                    col.child(self.render_cleanup_removal(removal, &drawer.progress_shown, cx))
                })
                .children(listing.groups.iter().map(|group| {
                    self.render_cleanup_group(
                        group,
                        listing,
                        drawer.ai_pick.as_ref(),
                        drawer.collapsed.contains(&group.kind),
                        drawer.removal.is_some(),
                        cx,
                    )
                })),
        }
    }

    /// Stop: cancels the scan or removal, except a command running as the
    /// administrator, while which it is dimmed and refused.
    fn render_cleanup_stop(&self, drawer: &CleanupDrawer, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id("cleanup-stop")
            .debug_selector(|| "cleanup-stop".into())
            .px(px(10.))
            .py(px(4.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme.hover())))
            .when(drawer.root_running(), |stop| stop.opacity(0.5))
            .child(tr("Stop"))
            .on_click(cx.listener(|this, _, _, cx| this.stop_cleanup(cx)))
    }

    /// The drawer, or nothing while it is closed or hidden; `DrawerView` draws it.
    pub(super) fn render_cleanup_drawer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let drawer = self.shown_cleanup_drawer()?;
        let theme = &self.theme;
        let width = drawer_width(RightBarItem::Cleanup).unwrap_or(0.45);
        let close = div()
            .id("cleanup-drawer-close")
            .debug_selector(|| "cleanup-drawer-close".into())
            .flex()
            .items_center()
            .justify_center()
            .size(px(32.))
            .rounded(px(corners::control()))
            .text_color(rgb(theme.subtext()))
            .cursor_pointer()
            .tooltip(self.hint(tr("Close")))
            .hover(|style| {
                style
                    .bg(rgb(theme.hover()))
                    .text_color(rgb(theme.foreground))
            })
            .child(
                svg()
                    .path("icons/x.svg")
                    .size(px(14.))
                    .text_color(rgb(crate::icons::tint_for("icons/x.svg", theme.subtext()))),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_cleanup_drawer(cx);
            }));
        let panel = div()
            .id("cleanup-drawer")
            .debug_selector(|| "cleanup-drawer".into())
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(relative(width))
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
                        // Only while the drawer has the keyboard: with focus in
                        // a pane, Escape and IME composition stay the pane's.
                        if event.keystroke.key == "escape"
                            && !event.keystroke.modifiers.modified()
                            && escape_focus.is_focused(window)
                        {
                            cx.stop_propagation();
                            this.cleanup_drawer_escape(window, cx);
                        }
                    }))
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .px(px(12.))
                    .py(px(6.))
                    .border_b_1()
                    .border_color(rgb(theme.active))
                    .child(
                        div()
                            .debug_selector(|| "cleanup-title".into())
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(drawer.title()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .when(
                                matches!(drawer.scan, Scan::Done(_)) && drawer.removal.is_none(),
                                |actions| {
                                    actions.child(
                                        div()
                                            .id("cleanup-rescan")
                                            .debug_selector(|| "cleanup-rescan".into())
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .size(px(32.))
                                            .rounded(px(corners::control()))
                                            .cursor_pointer()
                                            .tooltip(self.hint(tr("Scan again")))
                                            .hover(|style| style.bg(rgb(theme.hover())))
                                            .child(
                                                svg()
                                                    .path("icons/refresh.svg")
                                                    .size(px(14.))
                                                    .text_color(rgb(crate::icons::tint_for(
                                                        "icons/refresh.svg",
                                                        theme.subtext(),
                                                    ))),
                                            )
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.scan_cleanup(ScanOrigin::User, window, cx);
                                            })),
                                    )
                                },
                            )
                            .when(drawer.busy(), |actions| {
                                actions.child(self.render_cleanup_stop(drawer, cx))
                            })
                            .child(close),
                    ),
            )
            .child(
                div()
                    .id("cleanup-drawer-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.render_cleanup_body(drawer, cx)),
            )
            .when_some(drawer.listing(), |panel, listing| {
                panel.child(self.render_cleanup_footer(drawer, listing, cx))
            })
            .when_some(
                drawer.listing().filter(|_| drawer.confirming),
                |panel, listing| panel.child(self.render_cleanup_confirm(listing, cx)),
            )
            .with_animation(
                "cleanup-drawer-slide",
                Animation::new(SLIDE).with_easing(ease_out_quint()),
                move |panel, delta| panel.right(relative(-width * (1. - delta))),
            );
        // `cached::DrawerView` places it beside the right bar.
        Some(
            div()
                .relative()
                .size_full()
                .child(
                    div()
                        .id("cleanup-drawer-scrim")
                        .debug_selector(|| "cleanup-drawer-scrim".into())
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
}
