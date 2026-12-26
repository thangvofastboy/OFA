//! AI auto-select action, hero overview card, and Polkit status controls
//! inside the Clean up drawer.
use super::{CleanupDrawer, HerdrWindow, Scan, bars, palette, pick::Listing};
use crate::{
    cleanup::{self, AiPickResult, AiPickSource, polkit},
    config::corners,
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};

pub(super) enum AiPickState {
    Done(AiPickResult),
    Running,
}

impl AiPickState {
    pub(super) fn picks(&self, index: usize) -> bool {
        match self {
            Self::Done(result) => result.indices.binary_search(&index).is_ok(),
            Self::Running => false,
        }
    }
}

impl HerdrWindow {
    /// Starts AI (or rule-based) auto-selection off the UI thread.
    pub(super) fn start_cleanup_ai_pick(&mut self, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        if drawer.removal.is_some() || matches!(drawer.ai_pick, Some(AiPickState::Running)) {
            return;
        }
        let Scan::Done(listing) = &drawer.scan else {
            return;
        };
        let candidates = listing.ai_candidates(None, cleanup::auto::Allowance::Drawer);
        let scan_id = drawer.scan_id;
        let company = crate::company::active(cx);
        let enabled_model = company
            .assistant
            .enabled
            .then(|| company.assistant.model().to_owned());

        drawer.ai_pick = Some(AiPickState::Running);
        let bg = cx.background_executor().spawn(async move {
            cleanup::ai_pick::pick(&candidates, false, enabled_model.as_deref())
        });
        let ui_task = cx.spawn(async move |this, cx| {
            let result = bg.await;
            let _ = this.update(cx, |this, cx| {
                let Some(drawer) = &mut this.cleanup_drawer else {
                    return;
                };
                if drawer.scan_id != scan_id || drawer.removal.is_some() {
                    return;
                }
                if let Scan::Done(listing) = &mut drawer.scan {
                    listing.apply_ticks(&result.indices);
                }
                drawer.ai_pick = Some(AiPickState::Done(result));
                drawer._ai_task = None;
                cx.notify();
            });
        });
        drawer._ai_task = Some(ui_task);
        cx.notify();
    }

    pub(super) fn dismiss_cleanup_ai_pick(&mut self, cx: &mut Context<Self>) {
        if let Some(drawer) = &mut self.cleanup_drawer {
            drawer.ai_pick = None;
            drawer._ai_task = None;
            cx.notify();
        }
    }

    pub(super) fn clear_cleanup_ticks(&mut self, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        if let (Scan::Done(listing), None) = (&mut drawer.scan, &drawer.removal) {
            listing.clear_ticks();
            drawer.ai_pick = None;
            cx.notify();
        }
    }

    pub(super) fn toggle_remember_polkit(&mut self, cx: &mut Context<Self>) {
        if let Some(drawer) = &mut self.cleanup_drawer {
            drawer.remember_polkit = !drawer.remember_polkit;
            cx.notify();
        }
    }

    pub(super) fn revoke_cleanup_polkit(&mut self, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        if drawer.removal.is_some() || drawer.revoking_polkit {
            return;
        }
        drawer.revoking_polkit = true;
        let bg = cx.background_executor().spawn(async { polkit::revoke() });
        cx.spawn(async move |this, cx| {
            let result = bg.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(drawer) = &mut this.cleanup_drawer {
                    drawer.revoking_polkit = false;
                    if result.is_ok() {
                        drawer.polkit_installed = false;
                        drawer.remember_polkit = cfg!(target_os = "linux");
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Hero card at top of scan results: selected vs reclaimable total,
    /// category breakdown bar, AI Auto-Select, Clear, and Polkit badge.
    pub(super) fn render_cleanup_hero(
        &self,
        drawer: &CleanupDrawer,
        listing: &Listing,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let accent: Hsla = crate::menu::accent(theme).into();
        let locked = drawer.removal.is_some();
        let ai_running = matches!(drawer.ai_pick, Some(AiPickState::Running));
        let chosen_size = listing.chosen_size().text();
        let total_size = listing.total_size().text();
        let chosen_count = listing.chosen_count();
        let scan_key = drawer.scan_id.unwrap_or(0);

        let segments: Vec<(Hsla, f32)> = listing
            .group_shares()
            .into_iter()
            .filter_map(|(kind, share)| {
                let group = palette::groups_of(kind).next()?;
                Some((rgb(palette::color(theme, group)).into(), share))
            })
            .collect();

        let ai_button = div()
            .id("cleanup-ai-pick")
            .debug_selector(|| "cleanup-ai-pick".into())
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(10.))
            .py(px(5.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(accent)
            .bg(accent.opacity(0.14))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(theme.foreground))
            .when(!locked && !ai_running, |btn| {
                btn.cursor_pointer()
                    .hover(|style| style.bg(accent.opacity(0.24)))
                    .on_click(cx.listener(|this, _, _, cx| this.start_cleanup_ai_pick(cx)))
            })
            .when(locked || ai_running, |btn| btn.opacity(0.55))
            .child(
                svg()
                    .path("icons/star.svg")
                    .size(px(12.))
                    .text_color(accent),
            )
            .child(if ai_running {
                tr("AI picking...")
            } else {
                tr("AI Auto-Select")
            });

        let clear_button = div()
            .id("cleanup-clear-ticks")
            .debug_selector(|| "cleanup-clear-ticks".into())
            .px(px(8.))
            .py(px(5.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .text_xs()
            .text_color(rgb(theme.subtext()))
            .when(!locked && listing.any_chosen(), |btn| {
                btn.cursor_pointer()
                    .hover(|style| {
                        style
                            .bg(rgb(theme.hover()))
                            .text_color(rgb(theme.foreground))
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.clear_cleanup_ticks(cx)))
            })
            .when(locked || !listing.any_chosen(), |btn| btn.opacity(0.45))
            .child(tr("Clear"));

        let hero = div()
            .debug_selector(|| "cleanup-hero".into())
            .flex()
            .flex_col()
            .gap(px(8.))
            .mx(px(12.))
            .mt(px(10.))
            .mb(px(4.))
            .p(px(10.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.background))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(6.))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(theme.foreground))
                                    .child(chosen_size),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(theme.subtext()))
                                    .child(trf("of {} reclaimable", &[&total_size])),
                            ),
                    )
                    .child(
                        div()
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(corners::control()))
                            .bg(rgb(theme.active))
                            .text_xs()
                            .text_color(rgb(theme.subtext()))
                            .child(trf("{} selected", &[&chosen_count])),
                    ),
            )
            .when(!segments.is_empty(), |card| {
                card.child(bars::stacked(
                    "cleanup-overview-share",
                    scan_key,
                    segments,
                    rgb(theme.active).into(),
                ))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(ai_button)
                            .child(clear_button),
                    )
                    .when(
                        cfg!(target_os = "linux")
                            && (listing.has_system_items() || drawer.polkit_installed),
                        |row| row.child(self.render_polkit_pill(drawer, accent, cx)),
                    ),
            );

        div()
            .flex()
            .flex_col()
            .child(hero)
            .when_some(drawer.ai_pick.as_ref(), |col, state| {
                col.child(self.render_ai_banner(state, accent, cx))
            })
    }

    fn render_polkit_pill(
        &self,
        drawer: &CleanupDrawer,
        accent: Hsla,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        if drawer.polkit_installed {
            div()
                .debug_selector(|| "cleanup-polkit-active".into())
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(7.))
                .py(px(3.))
                .rounded(px(corners::control()))
                .border_1()
                .border_color(accent.opacity(0.45))
                .text_xs()
                .child(div().text_color(accent).child(tr("Polkit saved")))
                .child(
                    div()
                        .id("cleanup-polkit-revoke")
                        .debug_selector(|| "cleanup-polkit-revoke".into())
                        .text_color(rgb(theme.subtext()))
                        .when(!drawer.revoking_polkit && drawer.removal.is_none(), |btn| {
                            btn.cursor_pointer()
                                .hover(|style| style.text_color(rgb(theme.foreground)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.revoke_cleanup_polkit(cx);
                                }))
                        })
                        .child(if drawer.revoking_polkit {
                            tr("Revoking...")
                        } else {
                            tr("Revoke")
                        }),
                )
        } else {
            div()
                .px(px(7.))
                .py(px(3.))
                .rounded(px(corners::control()))
                .bg(rgb(theme.active))
                .text_xs()
                .text_color(rgb(theme.muted))
                .child(tr("1 admin prompt"))
        }
    }

    fn render_ai_banner(&self, state: &AiPickState, accent: Hsla, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let card = div()
            .debug_selector(|| "cleanup-ai-banner".into())
            .flex()
            .items_start()
            .gap(px(8.))
            .mx(px(12.))
            .my(px(4.))
            .px(px(10.))
            .py(px(8.))
            .rounded(px(corners::control()))
            .border_1()
            .border_color(accent.opacity(0.5))
            .bg(accent.opacity(0.08));
        match state {
            AiPickState::Running => card
                .items_center()
                .child(bars::pulse("cleanup-ai-pulse", accent))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(tr("AI is analyzing safe items to reclaim...")),
                ),
            AiPickState::Done(result) => {
                let badge = match result.source {
                    AiPickSource::Claude => tr("AI"),
                    AiPickSource::Rules => tr("Smart Rules"),
                };
                card.child(
                    div()
                        .flex_none()
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(corners::control()))
                        .bg(accent.opacity(0.22))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme.foreground))
                        .child(badge),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(rgb(theme.foreground))
                        .child(result.summary.clone()),
                )
                .child(
                    div()
                        .id("cleanup-ai-dismiss")
                        .debug_selector(|| "cleanup-ai-dismiss".into())
                        .flex()
                        .flex_none()
                        .size(px(20.))
                        .items_center()
                        .justify_center()
                        .rounded(px(corners::control()))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(theme.hover())))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.dismiss_cleanup_ai_pick(cx);
                        }))
                        .child(svg().path("icons/x.svg").size(px(11.)).text_color(rgb(
                            crate::icons::tint_for("icons/x.svg", theme.subtext()),
                        ))),
                )
            }
        }
    }
}
