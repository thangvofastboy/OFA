use super::*;
use crate::{
    cleanup::{
        Outcome, Probed, Reason, Refused, Requested, Selection, WorkspaceJob, WorktreeState,
    },
    merged_cleanup::{
        Answer,
        tests::{answer, hold_removal, merged_window},
    },
};
use removal::{Removal, Wire};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Workspace `w4`, offered by a scan as merged and 1 MiB, as a job.
pub(super) fn job(view: &mut HerdrWindow) -> WorkspaceJob {
    merged_window(view);
    let snapshot = view.live.snapshot.clone().unwrap();
    let workspace = &snapshot.workspaces[4];
    let mut scanned = report(local_docker(DockerItems::default()));
    scanned.worktrees.workspaces.push(fixtures::Worktree {
        focused: false,
        label: workspace.label.clone(),
        number: Some(8),
        path: None,
        size: Some(CacheSize::Exact(1 << 20)),
        state: WorktreeState::Removable,
        workspace: workspace.workspace_id.clone(),
    });
    let cache = &view.menu.pr_cache;
    let selection = Selection::new(scanned.items(), &snapshot, |input| cache.get(input));
    selection.workspaces()[0].clone()
}

pub(super) fn probed(job: WorkspaceJob, _: &AtomicBool) -> Probed {
    Probed {
        job,
        report: Ok(crate::merged_cleanup::Report::default()),
        same_checkout: true,
    }
}

/// The daemon takes the request, which says nothing yet of the removal.
pub(super) fn accepted(_: &mut HerdrWindow, probed: Probed) -> Result<Requested, Box<Refused>> {
    Ok(probed.job.requested((0, 0), "req-1".into()))
}

fn busy(_: &mut HerdrWindow, probed: Probed) -> Result<Requested, Box<Refused>> {
    Err(Box::new(Refused {
        job: probed.job,
        reason: Reason::Busy,
    }))
}

/// Opens the drawer and runs a removal that leaves only `w4` to the daemon.
/// The scan runs under the caller's `slot` too, as in the app: a slot shared
/// by every caller lets a parallel test's scan refuse this one's.
pub(super) fn removing_w4(
    view: &Entity<HerdrWindow>,
    wire: Wire,
    slot: &'static Slot,
    cx: &mut VisualTestContext,
) {
    open_offered(view, slot, cx);
    let job = cx.update(|_, cx| view.update(cx, |view, _| job(view)));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let run = move |_, _: &Job<'_, _>| Outcome {
                workspaces: vec![job],
                ..Outcome::default()
            };
            view.start_cleanup_removal(slot, Selection::default(), run, wire, window, cx);
        })
    });
}

fn requested(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> usize {
    view.read_with(cx, |view, _| {
        match view
            .cleanup_drawer
            .as_ref()
            .and_then(|d| d.removal.as_ref())
        {
            Some(Removal::Worktrees(stage)) => stage.sent().count(),
            _ => 0,
        }
    })
}

fn summarised(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| {
        view.cleanup_drawer
            .as_ref()
            .is_some_and(|drawer| drawer.summary.is_some())
    })
}

fn gone(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
            snapshot
                .workspaces
                .retain(|workspace| workspace.workspace_id != "w4");
            view.live.snapshot = Some(Arc::new(snapshot));
            cx.notify();
        })
    });
}

/// The daemon says it removed the one worktree asked of it.
fn removed(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let sent = match view
                .cleanup_drawer
                .as_ref()
                .and_then(|d| d.removal.as_ref())
            {
                Some(Removal::Worktrees(stage)) => stage.sent().next().unwrap().0.clone(),
                _ => panic!("no worktree was requested"),
            };
            answer(view, &sent, Answer::Removed);
        })
    });
}

fn summary(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
) -> (String, Vec<(String, String)>, Vec<String>) {
    view.read_with(cx, |view, _| {
        let summary = view
            .cleanup_drawer
            .as_ref()
            .unwrap()
            .summary
            .as_ref()
            .unwrap();
        (
            summary.freed_text(),
            summary.skipped.clone(),
            summary.requested.clone(),
        )
    })
}

#[gpui::test]
fn a_worktree_shows_requested_until_the_daemon_has_dropped_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    removing_w4(
        &view,
        Wire {
            probe: probed,
            send: accepted,
        },
        &SLOT,
        cx,
    );
    tick_until(cx, |cx| requested(&view, cx) == 1);
    draw(cx);
    assert!(cx.debug_bounds("cleanup-requested").is_some());
    assert!(cx.debug_bounds("cleanup-removed").is_none());
    // Queued is not removed: nothing is freed and the result waits.
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(!summarised(&view, cx));

    removed(&view, cx);
    gone(&view, cx);
    tick_until(cx, |cx| summarised(&view, cx));
    let (freed, skipped, asked) = summary(&view, cx);
    assert_eq!(freed, "1.0 MiB");
    assert!(skipped.is_empty() && asked.is_empty());
}

#[gpui::test]
fn a_worktree_not_dropped_within_a_minute_is_reported_as_requested(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    removing_w4(
        &view,
        Wire {
            probe: probed,
            send: accepted,
        },
        &SLOT,
        cx,
    );
    tick_until(cx, |cx| summarised(&view, cx));
    let (freed, skipped, asked) = summary(&view, cx);
    assert_eq!(freed, "0 B", "not counted as freed");
    assert!(skipped.is_empty());
    assert_eq!(asked.len(), 1);
    draw(cx);
    assert!(cx.debug_bounds("cleanup-stayed").is_some());
}

#[gpui::test]
fn a_busy_daemon_is_retried_then_the_worktree_is_skipped_with_a_reason(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    removing_w4(
        &view,
        Wire {
            probe: probed,
            send: busy,
        },
        &SLOT,
        cx,
    );
    tick_until(cx, |cx| summarised(&view, cx));
    let (freed, skipped, asked) = summary(&view, cx);
    assert_eq!(freed, "0 B");
    assert!(asked.is_empty());
    assert_eq!(skipped.len(), 1);
    assert_eq!(skipped[0].1, "Another worktree removal was still waiting");
}

#[gpui::test]
fn another_removal_waiting_on_the_daemon_holds_the_next_back(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    fn never(_: &mut HerdrWindow, _: Probed) -> Result<Requested, Box<Refused>> {
        panic!("sent while another removal waited");
    }
    let (view, cx) = drawer_window(cx);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let candidate = merged_window(view);
            hold_removal(view, candidate);
        })
    });
    removing_w4(
        &view,
        Wire {
            probe: probed,
            send: never,
        },
        &SLOT,
        cx,
    );
    tick_until(cx, |cx| summarised(&view, cx));
    let (_, skipped, _) = summary(&view, cx);
    assert_eq!(skipped.len(), 1);
}

#[gpui::test]
fn a_workspace_that_only_disappeared_is_not_counted_as_freed(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    removing_w4(
        &view,
        Wire {
            probe: probed,
            send: accepted,
        },
        &SLOT,
        cx,
    );
    tick_until(cx, |cx| requested(&view, cx) == 1);
    // Closed in Herdr, say: no answer says the worktree was removed.
    gone(&view, cx);
    tick_until(cx, |cx| summarised(&view, cx));
    let (freed, skipped, asked) = summary(&view, cx);
    assert_eq!(freed, "0 B");
    assert!(skipped.is_empty());
    assert_eq!(asked.len(), 1);
}

#[gpui::test]
fn a_stop_after_the_last_item_still_stops_the_worktrees(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    fn never(_: &mut HerdrWindow, _: Probed) -> Result<Requested, Box<Refused>> {
        panic!("a stopped removal sent a worktree")
    }
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    let job = cx.update(|_, cx| view.update(cx, |view, _| job(view)));
    let label = rows::label(job.item().target());
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            // Stop lands after the removal's last check, before its result is read.
            let run = move |_, task: &Job<'_, _>| {
                task.cancel_flag().store(true, Ordering::Release);
                Outcome {
                    workspaces: vec![job],
                    ..Outcome::default()
                }
            };
            let wire = Wire {
                probe: probed,
                send: never,
            };
            view.start_cleanup_removal(&REMOVAL, Selection::default(), run, wire, window, cx);
        })
    });
    tick_until(cx, |cx| summarised(&view, cx));
    let (_, skipped, _) = summary(&view, cx);
    assert!(skipped.contains(&(label, reasons::text(&Reason::Cancelled))));
}
