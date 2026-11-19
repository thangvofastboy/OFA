//! The Clean up drawer on the window's right: scans this machine for what
//! could be freed, and shows it by group with sizes and why anything is kept.
//! Read-only for now; nothing here removes a thing. The scan runs on a thread
//! of its own (see `background_run`) and stops when the drawer closes.
mod rows;

use super::{HerdrWindow, right_bar::drawer_width};
use crate::{
    background_run::{self, Job, Slot},
    cleanup::{self, Input, Report, Step},
    config::{RightBarItem, corners},
    i18n::tr,
    pull_request::Origin,
};
use gpui::{prelude::*, *};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// One scan at a time across every window: two would walk the same disks.
static SCAN: Slot = Slot::new();

/// How long the drawer takes to slide in.
const SLIDE: Duration = Duration::from_millis(180);

/// What a finished scan hands the drawer.
struct Scanned {
    /// The directories panes are in, as given and as they resolve.
    open: Vec<PathBuf>,
    report: Report,
}

/// Why there is nothing to show.
#[derive(Debug)]
enum Failure {
    /// Another scan is still running or still stopping.
    Busy,
    /// The shown session is not this machine's own daemon, whose paths and
    /// Docker the scan could not mean.
    NotLocal,
    Scan(cleanup::Error),
    Spawn(std::io::Error),
    /// The scan's thread ended without a result.
    Stopped,
}

impl Failure {
    fn text(&self) -> String {
        match self {
            Self::Busy => {
                tr("A scan is still running or stopping. Close this and try again.").to_owned()
            }
            Self::NotLocal => {
                tr("Clean up scans this machine. Switch to its local session.").to_owned()
            }
            Self::Scan(error) => error.to_string(),
            Self::Spawn(error) => error.to_string(),
            Self::Stopped => tr("The scan stopped unexpectedly.").to_owned(),
        }
    }
}

impl From<background_run::Error> for Failure {
    fn from(error: background_run::Error) -> Self {
        match error {
            background_run::Error::AlreadyRunning => Self::Busy,
            background_run::Error::Spawn(error) => Self::Spawn(error),
            background_run::Error::Stopped => Self::Stopped,
        }
    }
}

/// Asks the scan to stop when dropped, however the drawer goes: its button,
/// its scrim, another drawer replacing it, or the window closing.
struct Canceller(Arc<AtomicBool>);

impl Drop for Canceller {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

enum Scan {
    Done(Vec<rows::Group>),
    Failed(Failure),
    Running {
        progress: Arc<Mutex<Option<Step>>>,
        _cancel: Canceller,
    },
}

pub(crate) struct CleanupDrawer {
    collapsed: HashSet<rows::Kind>,
    scan: Scan,
    /// Follows the scan; dropped with the drawer.
    _task: Option<Task<()>>,
}

impl CleanupDrawer {
    fn failed(failure: Failure) -> Self {
        Self {
            collapsed: HashSet::new(),
            scan: Scan::Failed(failure),
            _task: None,
        }
    }
}

/// `cwds` as given and, where it differs, as it resolves, so a pane in a
/// symlinked folder still counts as inside its checkout. Touches the disk:
/// call it on the scan's thread.
fn with_resolved(cwds: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut all = Vec::with_capacity(cwds.len());
    for cwd in cwds {
        if let Ok(resolved) = std::fs::canonicalize(&cwd)
            && resolved != cwd
        {
            all.push(resolved);
        }
        all.push(cwd);
    }
    all
}

impl HerdrWindow {
    pub(super) fn toggle_cleanup_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cleanup_drawer.is_some() {
            return self.close_cleanup_drawer(cx);
        }
        // One drawer at a time.
        self.close_orchestrator_popup(window, cx);
        let local = self.pr_origin() == Some(Origin::Local);
        let Some(snapshot) = self.live.snapshot.as_ref().filter(|_| local) else {
            self.cleanup_drawer = Some(CleanupDrawer::failed(Failure::NotLocal));
            return cx.notify();
        };
        let cache = &self.menu.pr_cache;
        let input = Input::new(
            snapshot,
            |input| cache.get(input),
            |input| cache.looked_up(input),
        );
        let cwds: Vec<PathBuf> = snapshot
            .panes
            .iter()
            .flat_map(|pane| [&pane.cwd, &pane.foreground_cwd])
            .flatten()
            .map(PathBuf::from)
            .filter(|cwd| cwd.is_absolute())
            .collect();
        self.start_cleanup_scan(
            &SCAN,
            move |job| {
                let report =
                    cleanup::scan(&input, chrono::Utc::now(), job.cancel_flag(), |step| {
                        *job.progress()
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner) = Some(step);
                    })?;
                Ok(Scanned {
                    open: with_resolved(cwds),
                    report,
                })
            },
            window,
            cx,
        );
    }

    /// Opens the drawer on `job`, run under `slot`, and follows it.
    fn start_cleanup_scan(
        &mut self,
        slot: &'static Slot,
        job: impl FnOnce(&Job<'_, Option<Step>>) -> cleanup::Result<Scanned> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let drawer = match background_run::start(slot, "ofa-cleanup-scan", None, job) {
            Ok(run) => {
                let progress = run.progress();
                let cancel = Canceller(run.canceller());
                let task = background_run::watch(run, window, cx, |this, outcome, _, cx| {
                    this.finish_cleanup_scan(outcome, cx);
                });
                CleanupDrawer {
                    collapsed: HashSet::new(),
                    scan: Scan::Running {
                        progress,
                        _cancel: cancel,
                    },
                    _task: Some(task),
                }
            }
            Err(error) => CleanupDrawer::failed(error.into()),
        };
        self.cleanup_drawer = Some(drawer);
        cx.notify();
    }

    fn finish_cleanup_scan(
        &mut self,
        outcome: Result<cleanup::Result<Scanned>, background_run::Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        drawer.scan = match outcome {
            Ok(Ok(scanned)) => Scan::Done(rows::groups(&scanned.report, &scanned.open)),
            Ok(Err(error)) => Scan::Failed(Failure::Scan(error)),
            Err(error) => Scan::Failed(error.into()),
        };
        cx.notify();
    }

    /// Closes the drawer, which stops a scan still running.
    pub(crate) fn close_cleanup_drawer(&mut self, cx: &mut Context<Self>) {
        if self.cleanup_drawer.take().is_some() {
            cx.notify();
        }
    }

    fn toggle_cleanup_group(&mut self, kind: rows::Kind, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        if !drawer.collapsed.remove(&kind) {
            drawer.collapsed.insert(kind);
        }
        cx.notify();
    }

    fn render_cleanup_group(
        &self,
        group: &rows::Group,
        collapsed: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let (kind, id) = (group.kind, group.kind.id());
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
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(group.title()),
            )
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
        let lines = group.lines.iter().map(|line| {
            div()
                .flex()
                .items_start()
                .gap(px(8.))
                .px(px(12.))
                .pl(px(30.))
                .py(px(4.))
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
                    .children(group.notes.iter().cloned().map(note))
                    .when(empty, |col| {
                        col.child(note(tr("Nothing to clean up.").to_owned()))
                    })
            })
    }

    fn render_cleanup_body(&self, drawer: &CleanupDrawer, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        match &drawer.scan {
            Scan::Running { progress, .. } => {
                let step = *progress.lock().unwrap_or_else(PoisonError::into_inner);
                let (label, fraction) = rows::scanning(step);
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
                                        .text_color(rgb(crate::icons::tint_for(
                                            spinner,
                                            theme.subtext(),
                                        )))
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
                        fraction,
                        crate::menu::accent(theme).into(),
                        rgb(theme.active).into(),
                    ))
            }
            Scan::Failed(failure) => div()
                .debug_selector(|| "cleanup-failure".into())
                .p(px(12.))
                .text_color(rgb(theme.muted))
                .child(failure.text()),
            Scan::Done(groups) => div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(px(12.))
                        .py(px(8.))
                        .text_xs()
                        .text_color(rgb(theme.muted))
                        .child(tr("Preview only. Nothing is deleted.")),
                )
                .children(groups.iter().map(|group| {
                    self.render_cleanup_group(group, drawer.collapsed.contains(&group.kind), cx)
                })),
        }
    }

    /// The drawer, or nothing while it is closed.
    pub(super) fn render_cleanup_drawer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let drawer = self.cleanup_drawer.as_ref()?;
        let theme = &self.theme;
        let width = drawer_width(RightBarItem::Cleanup).unwrap_or(0.45);
        let close = div()
            .id("cleanup-drawer-close")
            .debug_selector(|| "cleanup-drawer-close".into())
            .flex()
            .items_center()
            .justify_center()
            .size(px(26.))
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
            .on_click(cx.listener(|this, _, _, cx| this.close_cleanup_drawer(cx)));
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
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr(RightBarItem::Cleanup.label())),
                    )
                    .child(close),
            )
            .child(
                div()
                    .id("cleanup-drawer-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.render_cleanup_body(drawer, cx)),
            )
            .with_animation(
                "cleanup-drawer-slide",
                Animation::new(SLIDE).with_easing(ease_out_quint()),
                move |panel, delta| panel.right(relative(-width * (1. - delta))),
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
                        .id("cleanup-drawer-scrim")
                        .debug_selector(|| "cleanup-drawer-scrim".into())
                        .absolute()
                        .size_full()
                        .bg(hsla(0., 0., 0., 0.32))
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| this.close_cleanup_drawer(cx)),
                        ),
                )
                .child(panel)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
