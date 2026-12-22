//! The Clean up drawer on the window's right: scans this machine for what
//! could be freed, and shows it by group with sizes and why anything is kept.
//! The user ticks what to delete and confirms; `cleanup` checks each item
//! again as it removes it. Scan and removal run on a thread of their own
//! (see `background_run`), share one slot, and stop when the drawer closes.
mod ai;
mod cached;
mod control;
mod home_rows;
mod palette;
mod phone;
mod pick;
mod reasons;
mod removal;
mod report;
mod rows;
mod view;

pub(crate) use self::cached::DrawerView;
use self::{
    ai::AiPickState,
    pick::Listing,
    removal::{Removal, Summary},
};
use super::{HerdrWindow, drawer_kit::bars, right_bar::drawer_width};
use crate::{
    background_run::{self, Job, Slot},
    cleanup::{self, Input, Report, RunSpace, Snapshot, Step},
    config::{RightBarItem, corners},
    i18n::{tr, trf},
    pull_request::Origin,
};
use gpui::{prelude::*, *};
use std::{
    cell::Cell,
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
    polkit_installed: bool,
    report: Report,
}

/// Why there is nothing to show.
#[derive(Debug)]
enum Failure {
    /// Another scan is still running or still stopping.
    Busy,
    /// Another scan or removal holds the slot when a removal starts.
    RemovalBusy,
    /// A removal's thread ended without a result.
    RemovalStopped,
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
            Self::RemovalBusy => {
                tr("A scan or removal is still running or stopping. Close this and try again.")
                    .to_owned()
            }
            Self::RemovalStopped => {
                tr("The removal stopped unexpectedly. Some items may already have been deleted.")
                    .to_owned()
            }
        }
    }
}

impl Failure {
    /// `error` of a removal, which says things a scan's does not.
    fn removal(error: background_run::Error) -> Self {
        match error {
            background_run::Error::AlreadyRunning => Self::RemovalBusy,
            background_run::Error::Stopped => Self::RemovalStopped,
            other => other.into(),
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

/// Why the last attempt to remove did not start. It is told through the
/// scan that follows it, and dropped by the one after.
#[derive(Debug)]
struct Notice {
    failure: Failure,
    /// A scan finished since it was set.
    scanned: bool,
}

impl From<Failure> for Notice {
    fn from(failure: Failure) -> Self {
        Self {
            failure,
            scanned: false,
        }
    }
}

/// Asks the scan to stop when dropped, however the drawer goes: its Close
/// button, Escape, another drawer replacing it, or the window closing.
struct Canceller(Arc<AtomicBool>);

impl Drop for Canceller {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

enum Scan {
    Done(Box<Listing>),
    Failed(Failure),
    Running {
        progress: Arc<Mutex<Option<Step>>>,
        _cancel: Canceller,
    },
}

pub(crate) struct CleanupDrawer {
    ai_pick: Option<AiPickState>,
    collapsed: HashSet<rows::Kind>,
    /// The confirmation is open.
    confirming: bool,
    /// Keyboard focus of the drawer, so Escape is its own only while the user
    /// is in it; None until shown in a window.
    focus: Option<FocusHandle>,
    /// Why the last attempt to remove did not start.
    notice: Option<Notice>,
    /// What phones asked of this drawer; kept across scans.
    phone: phone::Phone,
    /// Whether OFA's Polkit helper + rule is currently installed on Linux.
    polkit_installed: bool,
    /// Where the removal's bar was last drawn going.
    progress_shown: Cell<bars::Eased>,
    /// Password prompts the open confirmation announces.
    prompts: usize,
    /// Whether to install OFA's Polkit policy on the first admin cleanup.
    remember_polkit: bool,
    /// Set while something is being removed.
    removal: Option<Removal>,
    revoking_polkit: bool,
    /// Free space around the last run: `before` is that of the scan it started from.
    run_space: RunSpace,
    scan: Scan,
    /// The finished scan's id, unique across windows, which a phone's
    /// request must name.
    scan_id: Option<u64>,
    /// Free space read, off the UI thread, alongside this scan.
    scan_space: Snapshot,
    /// What the last removal did, kept across the scan that follows it.
    summary: Option<Summary>,
    _ai_task: Option<Task<()>>,
    /// Follows the scan or the removal; dropped with the drawer.
    _task: Option<Task<()>>,
}

impl CleanupDrawer {
    fn new(scan: Scan, task: Option<Task<()>>) -> Self {
        Self {
            ai_pick: None,
            collapsed: HashSet::new(),
            confirming: false,
            focus: None,
            notice: None,
            phone: phone::Phone::default(),
            polkit_installed: false,
            progress_shown: Cell::default(),
            prompts: 0,
            remember_polkit: cfg!(target_os = "linux"),
            removal: None,
            revoking_polkit: false,
            run_space: RunSpace::default(),
            scan,
            scan_id: None,
            scan_space: Snapshot::default(),
            summary: None,
            _ai_task: None,
            _task: task,
        }
    }

    fn failed(failure: Failure) -> Self {
        Self::new(Scan::Failed(failure), None)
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
            self.close_cleanup_drawer(cx);
            return;
        }
        self.open_cleanup_drawer(window, cx);
    }

    /// Opens the drawer on a fresh scan. Only with none open: showing a
    /// drawer replaces the open one, which cancels what it runs.
    fn open_cleanup_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // One drawer at a time.
        self.close_claude_drawer(cx);
        self.close_orchestrator_popup(window, cx);
        self.scan_cleanup(window, cx);
    }

    /// Scans this machine from scratch, in the drawer that is open or opens.
    fn scan_cleanup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(drawer) = &mut self.cleanup_drawer
            && drawer.starting()
        {
            drawer.notice = Some(Failure::RemovalBusy.into());
            return cx.notify();
        }
        let local = self.pr_origin() == Some(Origin::Local);
        let Some(snapshot) = self.live.snapshot.as_ref().filter(|_| local) else {
            self.show_cleanup_drawer(CleanupDrawer::failed(Failure::NotLocal), window, cx);
            return;
        };
        let cache = &self.menu.pr_cache;
        let mut input = Input::new(
            snapshot,
            |input| cache.get(input),
            |input| cache.looked_up(input),
        );
        input.running = cleanup::RunningPolicy::from(&self.config.cleanup);
        let cwds: Vec<PathBuf> = snapshot
            .panes
            .iter()
            .flat_map(|pane| [&pane.cwd, &pane.foreground_cwd])
            .flatten()
            .map(PathBuf::from)
            .filter(|cwd| cwd.is_absolute())
            .collect();
        // Beside the scan, never in it: a hung mount must not stall Clean up.
        let space = Snapshot::start();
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
                    polkit_installed: cleanup::polkit::polkit_active(),
                    report,
                })
            },
            window,
            cx,
        );
        if let Some(drawer) = &mut self.cleanup_drawer {
            drawer.scan_space = space.clone();
        }
        self.notify_when_read(space, window, cx);
    }

    /// Repaints once `space` has been read, so what shows it never stays on
    /// "reading". Polls with a growing wait, bounded; off the render path.
    /// A read slower than the bound (about half a minute) is picked up by
    /// the next finished scan or the next time the drawer is shown.
    fn notify_when_read(&self, space: Snapshot, window: &mut Window, cx: &mut Context<Self>) {
        let executor = cx.background_executor().clone();
        cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let mut wait = Duration::from_millis(25);
                for _ in 0..12 {
                    if space.get().is_some() {
                        break;
                    }
                    executor.timer(wait).await;
                    wait = (wait * 2).min(Duration::from_secs(5));
                }
                // One last look: a read landing during the final wait still repaints.
                if space.get().is_some() {
                    let _ = this.update(cx, |this, cx| {
                        this.settle_cleanup_space();
                        cx.notify();
                    });
                }
            },
        )
        .detach();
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
                CleanupDrawer::new(
                    Scan::Running {
                        progress,
                        _cancel: cancel,
                    },
                    Some(task),
                )
            }
            Err(error) => CleanupDrawer::failed(error.into()),
        };
        self.show_cleanup_drawer(drawer, window, cx);
    }

    /// Shows `drawer` in place of the open one, keeping what its last
    /// removal did. The old one's task may be the caller, so it is let go
    /// to finish.
    fn show_cleanup_drawer(
        &mut self,
        mut drawer: CleanupDrawer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        drawer.focus = Some(focus);
        if let Some(mut old) = self.cleanup_drawer.take() {
            drawer.summary = old.summary.take();
            drawer.run_space = std::mem::take(&mut old.run_space);
            drawer.notice = old.notice.take().filter(|notice| !notice.scanned);
            // A waiting clean up is not carried: it goes with the old drawer.
            drawer.phone = std::mem::take(&mut old.phone);
            if let Some(task) = old._task.take() {
                task.detach();
            }
        }
        self.cleanup_drawer = Some(drawer);
        // The last run's space may have landed after `notify_when_read`
        // stopped looking; a drawer shown again picks it up.
        self.settle_cleanup_space();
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
        if let Some(notice) = &mut drawer.notice {
            notice.scanned = true;
        }
        let (polkit_installed, scan) = match outcome {
            Ok(Ok(scanned)) => (
                scanned.polkit_installed,
                Scan::Done(Box::new(Listing::new(&scanned.report, &scanned.open))),
            ),
            Ok(Err(error)) => (false, Scan::Failed(Failure::Scan(error))),
            Err(error) => (false, Scan::Failed(error.into())),
        };
        drawer.scan = scan;
        drawer.polkit_installed = polkit_installed;
        if polkit_installed {
            drawer.remember_polkit = false;
        }
        drawer.scan_id = matches!(drawer.scan, Scan::Done(_)).then(phone::next_scan_id);
        self.settle_cleanup_space();
        cx.notify();
    }

    /// Closes the drawer, which stops a scan or removal still running, but
    /// never while a command runs as the administrator: false then.
    pub(crate) fn close_cleanup_drawer(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(drawer) = &self.cleanup_drawer
            && !drawer.let_go()
        {
            return false;
        }
        if self.cleanup_drawer.take().is_some() {
            cx.notify();
        }
        true
    }

    /// Escape in the drawer: cancels the confirmation first, then closes the
    /// drawer and hands focus back to the window. While a removal runs it does
    /// nothing, so a stray key cannot stop it.
    fn cleanup_drawer_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drawer) = &self.cleanup_drawer else {
            return;
        };
        if drawer.removal.is_some() {
            return;
        }
        if drawer.confirming {
            self.cancel_cleanup_removal_ask(cx);
        } else {
            if self.close_cleanup_drawer(cx) {
                window.focus(&self.focus, cx);
            }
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

    /// Ticks or clears one removable item, unless a removal runs.
    fn toggle_cleanup_item(&mut self, item: usize, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        if let (Scan::Done(listing), None) = (&mut drawer.scan, &drawer.removal) {
            listing.toggle(item);
            cx.notify();
        }
    }

    fn toggle_cleanup_group_ticks(&mut self, kind: rows::Kind, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        if let (Scan::Done(listing), None) = (&mut drawer.scan, &drawer.removal) {
            listing.toggle_group(kind);
            cx.notify();
        }
    }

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
                    .when(!matches!(failure, Failure::NotLocal), |col| {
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
                                    this.scan_cleanup(window, cx);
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

    /// The drawer, or nothing while it is closed; `DrawerView` draws it.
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
            .when(drawer.root_running(), |close| close.opacity(0.5))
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
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr(RightBarItem::Cleanup.label())),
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
                                                this.scan_cleanup(window, cx);
                                            })),
                                    )
                                },
                            )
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
