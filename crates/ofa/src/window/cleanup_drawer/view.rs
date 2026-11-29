//! The parts of the drawer that remove: the delete button, the
//! confirmation, the progress of a removal, and its result.
use super::{
    CleanupDrawer, HerdrWindow, Scan,
    pick::Listing,
    removal::{Removal, Standing, Summary, removing, root_command},
    rows,
};
use crate::{
    config::corners,
    i18n::{tr, trf},
    progress::Progress,
};
use gpui::{prelude::*, *};
use std::{sync::PoisonError, time::Duration};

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
                            svg()
                                .path(spinner)
                                .size(px(14.))
                                .text_color(rgb(crate::icons::tint_for(spinner, theme.subtext())))
                                .with_animation(
                                    "cleanup-spinner",
                                    Animation::new(Duration::from_secs(1)).repeat(),
                                    |icon, delta| {
                                        icon.with_transformation(Transformation::rotate(
                                            percentage(delta),
                                        ))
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
                progress,
                crate::menu::accent(theme).into(),
                rgb(theme.active).into(),
            ))
    }

    /// What a removal in progress shows above the groups.
    pub(super) fn render_cleanup_removal(&self, removal: &Removal) -> Div {
        match removal {
            Removal::Running { progress, .. } => {
                let step = progress
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                let root = root_command(step.as_ref());
                let (label, fraction) = removing(step.as_ref());
                self.render_cleanup_progress(label, fraction).when(root, |col| {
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
                let (label, fraction) = stage.line();
                self.render_cleanup_progress(label, fraction)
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

    /// "Freed X" and what stayed, with why.
    pub(super) fn render_cleanup_summary(&self, summary: &Summary) -> Div {
        let theme = &self.theme;
        let stayed = summary
            .skipped
            .iter()
            .cloned()
            .chain(
                summary
                    .requested
                    .iter()
                    .map(|label| (label.clone(), tr("Requested").to_owned())),
            )
            .collect::<Vec<_>>();
        div()
            .debug_selector(|| "cleanup-summary".into())
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(12.))
            .py(px(8.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .child(
                div()
                    .debug_selector(|| "cleanup-freed".into())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(trf("Freed {}", &[&summary.freed.text()])),
            )
            .when(!stayed.is_empty(), |col| {
                col.child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(tr("Not removed")),
                )
                .children(stayed.into_iter().map(|(label, reason)| {
                    div()
                        .debug_selector(|| "cleanup-stayed".into())
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(label))
                        .child(div().text_xs().text_color(rgb(theme.muted)).child(reason))
                }))
            })
    }

    /// The delete button under the groups, which says what it would free.
    pub(super) fn render_cleanup_footer(
        &self,
        drawer: &CleanupDrawer,
        listing: &Listing,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let armed = drawer.removal.is_none() && listing.any_chosen();
        let size = listing.chosen_size().text();
        div()
            .flex()
            .flex_none()
            .justify_end()
            .px(px(12.))
            .py(px(8.))
            .border_t_1()
            .border_color(rgb(theme.active))
            .child(
                div()
                    .id("cleanup-delete")
                    .debug_selector(|| "cleanup-delete".into())
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(corners::control()))
                    .border_1()
                    .border_color(rgb(theme.active))
                    .bg(rgb(theme.active))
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

    /// The question before anything is removed: what, how many, and the
    /// warning for volumes.
    pub(super) fn render_cleanup_confirm(&self, listing: &Listing, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let danger = crate::menu::danger(theme);
        let prompts = self
            .cleanup_drawer
            .as_ref()
            .map_or(0, |drawer| drawer.prompts);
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
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Delete the selected items?")),
            )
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
            .when(prompts > 0, |card| {
                card.child(
                    div()
                        .debug_selector(|| "cleanup-confirm-prompts".into())
                        .child(trf(
                            "Up to {} administrator password prompt(s) follow, one per command.",
                            &[&prompts],
                        )),
                )
            })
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
