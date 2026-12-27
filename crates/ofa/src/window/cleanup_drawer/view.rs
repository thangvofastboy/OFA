//! The parts of the drawer that remove: the delete button, the
//! confirmation, the progress of a removal, and its result.
use super::{
    CleanupDrawer, HerdrWindow, Scan,
    bars::{self, Eased},
    pick::Listing,
    removal::{Removal, Standing, removing, root_command},
    rows,
};
use crate::{
    config::corners,
    i18n::{tr, trf},
    progress::Progress,
};
use gpui::{prelude::*, *};
use std::{cell::Cell, sync::PoisonError, time::Duration};

impl HerdrWindow {
    /// A spinner, a line, and a bar: a scan's or a removal's progress.
    pub(super) fn render_cleanup_progress(&self, label: String, progress: Progress) -> Div {
        let theme = &self.theme;
        let spinner = "icons/refresh.svg";
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div().debug_selector(|| "cleanup-spinner".into()).child(
                            crate::motion::repeating(
                                svg().path(spinner).size(px(14.)).text_color(rgb(
                                    crate::icons::tint_for(spinner, theme.subtext()),
                                )),
                                crate::power::effects(),
                                "cleanup-spinner",
                                Duration::from_secs(1),
                                0.,
                                |icon, delta| {
                                    icon.with_transformation(Transformation::rotate(percentage(
                                        delta,
                                    )))
                                },
                            ),
                        ),
                    )
                    .child(
                        div()
                            .debug_selector(|| "cleanup-progress-label".into())
                            .text_color(rgb(theme.muted))
                            .child(label),
                    ),
            )
            .child(crate::progress::bar(
                "cleanup-progress",
                // The spinner already shows it is alive: one repeating
                // animation at a time.
                match progress {
                    Progress::Working(fraction) => Progress::Fraction(fraction),
                    Progress::Busy => Progress::Fraction(0.),
                    other => other,
                },
                crate::menu::accent(theme).into(),
                rgb(theme.active).into(),
            ))
    }

    /// The row being worked on: a beating dot, its line, percentage badge,
    /// the program it runs, if any, and a bar easing from `from` to `to`.
    pub(super) fn render_cleanup_live(
        &self,
        label: String,
        command: Option<&str>,
        (from, to): (f32, f32),
    ) -> Div {
        let theme = &self.theme;
        let accent: Hsla = crate::menu::accent(theme).into();
        let pct = (to.clamp(0., 1.) * 100.).round() as u32;
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(bars::pulse("cleanup-pulse", accent))
                    .child(
                        div()
                            .debug_selector(|| "cleanup-progress-label".into())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(theme.muted))
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_none()
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(corners::control()))
                            .bg(rgb(theme.active))
                            .text_xs()
                            .text_color(rgb(theme.subtext()))
                            .child(format!("{pct}%")),
                    ),
            )
            .when_some(command, |col, command| {
                col.child(
                    div()
                        .debug_selector(|| "cleanup-command".into())
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(corners::control()))
                        .bg(rgb(theme.background))
                        .border_1()
                        .border_color(rgb(theme.active))
                        .text_xs()
                        .text_color(rgb(theme.subtext()))
                        .truncate()
                        .child(command.to_owned()),
                )
            })
            .child(bars::eased(
                "cleanup-progress",
                from,
                to,
                accent,
                rgb(theme.active).into(),
            ))
    }

    /// What a removal in progress shows above the groups.
    /// `shown` is where its bar was last drawn going.
    pub(super) fn render_cleanup_removal(
        &self,
        removal: &Removal,
        shown: &Cell<Eased>,
        cx: &mut Context<Self>,
    ) -> Div {
        match removal {
            Removal::Pending(pending) => self.render_cleanup_starting(pending, cx),
            Removal::Running { progress, .. } => {
                let step = progress
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                let root = root_command(step.as_ref());
                let (label, to) = removing(step.as_ref());
                let span = Eased::toward(shown, to);
                let command = step.as_ref().and_then(|step| step.command.as_deref());
                self.render_cleanup_live(label, command, span).when(root, |col| {
                    col.child(
                        div()
                            .debug_selector(|| "cleanup-root-lock".into())
                            .text_xs()
                            .text_color(rgb(self.theme.muted))
                            .child(tr(
                                "Running as the administrator: this cannot be stopped until it ends, since stopping dpkg midway can break the system.",
                            )),
                    )
                })
            }
            Removal::Worktrees(stage) => {
                let theme = &self.theme;
                let (label, to) = stage.line();
                self.render_cleanup_live(label, None, Eased::toward(shown, to))
                    .children(stage.sent().map(|(requested, kept)| {
                        let (selector, text) = match self.standing(requested, kept) {
                            Standing::Pending => ("cleanup-requested", tr("Requested").to_owned()),
                            Standing::Gone => ("cleanup-removed", tr("Removed").to_owned()),
                            Standing::Refused(message) => {
                                ("cleanup-refused", super::reasons::refused(&message))
                            }
                        };
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(rows::label(requested.item.target())),
                            )
                            .child(
                                div()
                                    .debug_selector(move || selector.into())
                                    .flex_none()
                                    .text_color(rgb(theme.muted))
                                    .child(text),
                            )
                    }))
            }
        }
    }

    /// The delete button under the groups, which says what it would free.
    pub(super) fn render_cleanup_footer(
        &self,
        drawer: &CleanupDrawer,
        listing: &Listing,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let danger = crate::menu::danger(theme);
        let armed = drawer.removal.is_none() && listing.any_chosen();
        let size = listing.chosen_size().text();
        let count = listing.chosen_count();
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .px(px(12.))
            .py(px(8.))
            .border_t_1()
            .border_color(rgb(theme.active))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(theme.subtext()))
                    .child(trf("{} item(s) selected", &[&count])),
            )
            .child(
                div()
                    .id("cleanup-delete")
                    .debug_selector(|| "cleanup-delete".into())
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(corners::control()))
                    .border_1()
                    .border_color(if armed { danger } else { rgb(theme.active) })
                    .text_color(if armed { danger } else { rgb(theme.foreground) })
                    .bg(rgb(theme.active))
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(armed, |button| {
                        button
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(theme.hover())))
                            .on_click(cx.listener(|this, _, _, cx| this.ask_cleanup_removal(cx)))
                    })
                    .when(!armed, |button| button.opacity(0.5))
                    .child(trf("Delete {}", &[&size])),
            )
    }

    /// The question before anything is removed: what, how many, the
    /// warning for volumes, and the running containers that will stop.
    pub(super) fn render_cleanup_confirm(&self, listing: &Listing, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let danger = crate::menu::danger(theme);
        let accent: Hsla = crate::menu::accent(theme).into();
        let (prompts, remember_polkit, polkit_installed) =
            self.cleanup_drawer
                .as_ref()
                .map_or((0, false, false), |drawer| {
                    (
                        drawer.prompts,
                        drawer.remember_polkit,
                        drawer.polkit_installed,
                    )
                });
        let button = |id: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .px(px(12.))
                .py(px(6.))
                .rounded(px(corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(theme.hover())))
        };
        let running = listing.running_chosen();
        let card = div()
            .debug_selector(|| "cleanup-confirm".into())
            .flex()
            .flex_col()
            .gap(px(10.))
            .w(relative(0.9))
            .px(px(16.))
            .py(px(12.))
            .rounded(px(corners::control()))
            .bg(rgb(theme.surface))
            .border_1()
            .border_color(rgb(crate::popup_style::hairline(theme)))
            .shadow(crate::popup_style::shadow())
            .child(
                div()
                    .debug_selector(|| "cleanup-confirm-title".into())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(super::remote::confirm_title(listing)),
            )
            .when(listing.device().is_some(), |card| {
                card.child(self.render_cleanup_device_chosen(listing))
            })
            .children(listing.chosen_counts().into_iter().map(|(kind, count)| {
                div().flex().justify_between().child(kind.title()).child(
                    div()
                        .text_color(rgb(theme.subtext()))
                        .child(trf("{} item(s)", &[&count])),
                )
            }))
            .when(listing.volume_chosen(), |card| {
                card.child(
                    div()
                        .debug_selector(|| "cleanup-confirm-volumes".into())
                        .text_color(danger)
                        .child(tr(
                            "Volumes may hold database data. Deleting them cannot be undone.",
                        )),
                )
            })
            .when(!running.is_empty(), |card| {
                let count: usize = running.iter().map(|(_, containers, _)| containers).sum();
                card.child(
                    div()
                        .debug_selector(|| "cleanup-confirm-running".into())
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(trf(
                            "{} running containers will be stopped, not removed. Their data stays.",
                            &[&count],
                        ))
                        .children(running.iter().map(|(name, _, gone)| {
                            div()
                                .text_xs()
                                .text_color(rgb(theme.subtext()))
                                .child(match gone {
                                    Some(folder) => format!("{name}: {folder}"),
                                    None => name.clone(),
                                })
                        })),
                )
            })
            .when(prompts > 0, |card| {
                card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .p(px(8.))
                        .rounded(px(corners::control()))
                        .bg(rgb(theme.background))
                        .border_1()
                        .border_color(rgb(theme.active))
                        .child(
                            div()
                                .debug_selector(|| "cleanup-confirm-prompts".into())
                                .text_xs()
                                .child(tr(
                                    "One administrator password prompt follows for all selected system items.",
                                )),
                        )
                        .when(cfg!(target_os = "linux"), |box_col| {
                            box_col.child(
                                div()
                                    .id("cleanup-remember-polkit")
                                    .debug_selector(|| "cleanup-remember-polkit".into())
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .text_xs()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_remember_polkit(cx);
                                    }))
                                    .child(crate::toggles::checkbox(theme, 14., remember_polkit))
                                    .child(div().flex_1().min_w_0().child(tr(
                                        "Don't ask again (install OFA Polkit policy)",
                                    ))),
                            )
                        }),
                )
            })
            .when(
                prompts == 0 && listing.has_chosen_system_items() && polkit_installed,
                |card| {
                    card.child(
                        div()
                            .text_xs()
                            .text_color(accent)
                            .child(tr(
                                "Using saved OFA Polkit authorization — no password prompt needed.",
                            )),
                    )
                },
            )
            .child(div().text_xs().text_color(rgb(theme.muted)).child(tr(
                "Each item is checked again just before it goes; any that changed are skipped.",
            )))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("cleanup-confirm-cancel")
                            .child(tr("Cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_cleanup_removal_ask(cx);
                            })),
                    )
                    .child(
                        // The warning hue marks it as destructive.
                        button("cleanup-confirm-delete")
                            .border_color(danger)
                            .text_color(danger)
                            .bg(rgb(theme.active))
                            .child(trf("Delete {}", &[&listing.chosen_size().text()]))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.confirm_cleanup_removal(window, cx);
                            })),
                    ),
            );
        div()
            .absolute()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(hsla(0., 0., 0., 0.4))
            .occlude()
            .child(card)
    }
}

impl CleanupDrawer {
    pub(super) fn listing(&self) -> Option<&Listing> {
        match &self.scan {
            Scan::Done(listing) => Some(listing),
            _ => None,
        }
    }
}
