//! The result of a removal: what each group freed, as bars in its row's
//! colour, the free space of each disk before the scan and after the run,
//! and what stayed, with why. Everything shown is prepared here once, when
//! the run ends or its space has been read; drawing only reads it.
use super::{HerdrWindow, bars, home_rows, palette, removal::Summary, rows};
use crate::{
    cleanup::{Freed, FreedByGroup, FreedGroup as Group, MountChange},
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};
use std::sync::atomic::{AtomicU64, Ordering};

/// One group's part of what a run freed.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct GroupBar {
    pub(super) group: Group,
    /// Its fraction of all bytes freed.
    pub(super) share: f32,
    pub(super) text: String,
}

/// One disk's free space around a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MountLine {
    pub(super) after: String,
    pub(super) before: String,
    /// The change, signed: other programs may write more than was freed.
    pub(super) gained: String,
    pub(super) label: String,
    /// Backed by memory: what went there freed RAM, not disk.
    pub(super) memory: bool,
}

/// The disks a run touched, read before the scan and after the run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Space {
    pub(super) mounts: Vec<MountLine>,
    /// One of them is Btrfs or ZFS, whose snapshots may keep what went.
    pub(super) snapshots: bool,
}

/// What the report shows besides the total and what stayed.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct RunReport {
    pub(super) groups: Vec<GroupBar>,
    /// Tells one run's report from the next, so its bars grow in once.
    pub(super) serial: u64,
    /// `None` until both reads of the free space are in.
    pub(super) space: Option<Space>,
}

impl RunReport {
    /// The report of a run whose groups freed `freed`, as measured; its
    /// space comes later.
    pub(super) fn new(freed: &FreedByGroup) -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        Self {
            groups: group_bars(freed.iter()),
            serial: SERIAL.fetch_add(1, Ordering::Relaxed),
            space: None,
        }
    }
}

/// What `freed` came to, said the way it is known.
pub(super) fn freed_text(freed: Freed) -> String {
    rows::bounded(freed.bytes, freed.at_least, freed.up_to)
}

/// Each group's bar, in report order. A group that freed no bytes it could
/// count, such as one of containers only, gets none.
pub(super) fn group_bars(freed: impl IntoIterator<Item = (Group, Freed)>) -> Vec<GroupBar> {
    let freed: Vec<(Group, Freed)> = freed
        .into_iter()
        .filter(|(_, freed)| freed.bytes > 0)
        .collect();
    let total: u64 = freed
        .iter()
        .fold(0, |sum, (_, freed)| sum.saturating_add(freed.bytes));
    freed
        .into_iter()
        .map(|(group, freed)| GroupBar {
            group,
            share: if total == 0 {
                0.
            } else {
                (freed.bytes as f64 / total as f64) as f32
            },
            text: freed_text(freed),
        })
        .collect()
}

/// `bytes` gained, or lost when negative, with its sign.
fn signed(bytes: i128) -> String {
    let size = rows::bytes_text(u64::try_from(bytes.unsigned_abs()).unwrap_or(u64::MAX));
    if bytes < 0 {
        format!("\u{2212}{size}")
    } else {
        format!("+{size}")
    }
}

/// The disks of `changes`, each once, as the report shows them.
pub(super) fn space(changes: &[MountChange]) -> Space {
    Space {
        mounts: changes
            .iter()
            .map(|change| {
                let point = change.mount.mount_point.display();
                let memory = change.mount.is_memory();
                MountLine {
                    after: rows::bytes_text(change.after),
                    before: rows::bytes_text(change.before),
                    gained: signed(change.gained()),
                    label: if memory {
                        trf("Memory ({})", &[&point])
                    } else {
                        point.to_string()
                    },
                    memory,
                }
            })
            .collect(),
        snapshots: changes
            .iter()
            .any(|change| change.mount.may_hold_snapshots()),
    }
}

/// What a group is called in the report: its drawer group's title, or
/// its command's for the administrator's group.
pub(super) fn title(group: Group) -> &'static str {
    match group {
        Group::System(part) => home_rows::part_title(part),
        other => rows::Kind::of(other).title(),
    }
}

impl Summary {
    /// What a finished removal tells: `skipped` items with why, and the
    /// worktrees still `requested` of the daemon. What stayed is put
    /// together here once, not on every frame.
    pub(super) fn new(
        freed: Freed,
        report: RunReport,
        skipped: Vec<(String, String)>,
        requested: Vec<String>,
    ) -> Self {
        let stayed = skipped
            .iter()
            .cloned()
            .chain(
                requested
                    .iter()
                    .map(|label| (label.clone(), tr("Requested").to_owned())),
            )
            .collect();
        Self {
            audit: None,
            by_group: FreedByGroup::default(),
            freed,
            report,
            requested,
            skipped,
            stayed,
            stopped: 0,
            unconfirmed: Vec::new(),
        }
    }

    /// The total freed, said the way it is known.
    pub(super) fn freed_text(&self) -> String {
        freed_text(self.freed)
    }
}

impl HerdrWindow {
    /// Copies the last run's free space into its report once both reads
    /// are in, so drawing never waits on them.
    pub(super) fn settle_cleanup_space(&mut self) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        let Some(summary) = drawer.summary.as_mut() else {
            return;
        };
        if summary.report.space.is_some() {
            return;
        }
        if let Some(changes) = drawer.run_space.changes() {
            summary.report.space = Some(space(&changes));
        }
    }

    /// The swatch leading a drawer group's header, in its bars' colours.
    pub(super) fn render_cleanup_swatch(&self, kind: rows::Kind) -> Div {
        bars::swatch(
            "cleanup-swatch",
            palette::groups_of(kind).map(|group| rgb(palette::color(&self.theme, group)).into()),
        )
    }

    /// "Freed X", what each group freed, the disks' free space, and what
    /// stayed, with why.
    pub(super) fn render_cleanup_summary(&self, summary: &Summary) -> Div {
        let theme = &self.theme;
        let report = &summary.report;
        let accent: Hsla = crate::menu::accent(theme).into();
        let track: Hsla = rgb(theme.active).into();
        let muted = rgb(theme.muted);
        let color = |group| -> Hsla { rgb(palette::color(theme, group)).into() };
        let counted = report.groups.iter().any(|bar| bar.share > 0.);
        div()
            .debug_selector(|| "cleanup-summary".into())
            .flex()
            .flex_col()
            .gap(px(6.))
            .mx(px(12.))
            .my(px(8.))
            .p(px(10.))
            .rounded(px(crate::config::corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.background))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        svg()
                            .path("icons/check.svg")
                            .size(px(14.))
                            .flex_none()
                            .text_color(accent),
                    )
                    .child(
                        div()
                            .debug_selector(|| "cleanup-freed".into())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(trf("Freed {}", &[&summary.freed_text()])),
                    ),
            )
            .when(summary.stopped > 0, |col| {
                col.child(
                    div()
                        .debug_selector(|| "cleanup-stopped".into())
                        .child(trf("Stopped {} containers", &[&summary.stopped])),
                )
            })
            .when_some(summary.audit.as_ref(), |col, audit| {
                col.child(
                    div()
                        .debug_selector(|| "cleanup-audit".into())
                        .text_xs()
                        .text_color(muted)
                        .child(audit.line()),
                )
            })
            .when(counted, |col| {
                col.child(bars::stacked(
                    "cleanup-share",
                    report.serial,
                    report
                        .groups
                        .iter()
                        .map(|bar| (color(bar.group), bar.share))
                        .collect(),
                    track,
                ))
            })
            .children(report.groups.iter().enumerate().map(|(position, bar)| {
                div()
                    .debug_selector(|| "cleanup-group-freed".into())
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(bars::swatch("cleanup-swatch", [color(bar.group)]))
                            .child(div().flex_1().min_w_0().truncate().child(title(bar.group)))
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(rgb(theme.subtext()))
                                    .child(bar.text.clone()),
                            ),
                    )
                    .child(bars::share(
                        "cleanup-group-bar",
                        report.serial,
                        position,
                        color(bar.group),
                        bar.share,
                        track,
                    ))
            }))
            .child(self.render_cleanup_space(report.space.as_ref(), !summary.requested.is_empty()))
            .when(!summary.unconfirmed.is_empty(), |col| {
                col.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(tr("May already be gone")),
                )
                .children(summary.unconfirmed.iter().map(|(label, reason)| {
                    div()
                        .debug_selector(|| "cleanup-unconfirmed".into())
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(label.clone()))
                        .child(div().text_xs().text_color(muted).child(reason.clone()))
                }))
            })
            .when(!summary.stayed.is_empty(), |col| {
                col.child(div().text_xs().text_color(muted).child(tr("Not removed")))
                    .children(summary.stayed.iter().map(|(label, reason)| {
                        div()
                            .debug_selector(|| "cleanup-stayed".into())
                            .flex()
                            .flex_col()
                            .child(div().truncate().child(label.clone()))
                            .child(div().text_xs().text_color(muted).child(reason.clone()))
                    }))
            })
    }

    /// One card per disk: its free space before the scan and after the run.
    fn render_cleanup_space(&self, space: Option<&Space>, waiting: bool) -> Div {
        let theme = &self.theme;
        let muted = rgb(theme.muted);
        let note = |text: &str| div().text_xs().text_color(muted).child(text.to_owned());
        let col = div().flex().flex_col().gap(px(4.)).pt(px(4.));
        let Some(space) = space else {
            return col.child(note(tr("Reading free space...")));
        };
        col.children(space.mounts.iter().map(|mount| {
            div()
                .debug_selector(|| "cleanup-space".into())
                .flex()
                .flex_col()
                .px(px(8.))
                .py(px(6.))
                .rounded(px(crate::config::corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(div().flex_1().min_w_0().truncate().child(mount.label.clone()))
                        .child(
                            div()
                                .flex_none()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(mount.gained.clone()),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(trf("{} free before, {} after", &[&mount.before, &mount.after])),
                )
                .when(mount.memory, |card| {
                    card.child(note(tr("Held in memory: this freed RAM, not disk")))
                })
        }))
        .when(space.snapshots, |col| {
            col.child(
                note(tr(
                    "Btrfs or ZFS snapshots may keep removed files, so the space may not come back yet",
                ))
                .debug_selector(|| "cleanup-snapshot-note".into()),
            )
        })
        .when(waiting, |col| {
            col.child(note(tr(
                "Worktrees Herdr still has to remove are not in these figures",
            )))
        })
    }
}
