use super::worktrees::{accepted, probed, removing_w4};
use super::*;
use crate::cleanup::{
    Error as ScanError, FailureKind, Freed, ItemKind, ItemRef, Outcome, Phase, Reason,
    RemovalStage, RemoveProgress, Selection, Skipped, State, Step,
};
use removal::Wire;
use std::sync::{atomic::Ordering, mpsc};

fn state(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> State {
    view.read_with(cx, |view, _| view.control_cleanup_state())
}

fn open(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.control_open_cleanup(ScanOrigin::Control, window, cx)
        })
    })
}

/// A mark the drawer in the window carries, to tell it from a new one.
fn mark(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let drawer = view.cleanup_drawer.as_mut().unwrap();
            drawer.collapsed.insert(rows::Kind::Docker);
        })
    });
}

fn marked(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    state_of(view, cx, |drawer| {
        drawer.collapsed.contains(&rows::Kind::Docker)
    })
}

fn state_of<T>(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    read: impl FnOnce(&CleanupDrawer) -> T,
) -> T {
    view.read_with(cx, |view, _| read(view.cleanup_drawer.as_ref().unwrap()))
}

#[gpui::test]
fn no_drawer_reads_as_closed_and_reading_never_opens_one(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    assert_eq!(state(&view, cx), State::Closed);
    assert_eq!(state(&view, cx), State::Closed);
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_none()));
}

#[gpui::test]
fn opening_a_closed_drawer_opens_it_and_a_second_open_leaves_it_alone(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    // The fixture is not the local daemon's session: no scan starts.
    assert!(!open(&view, cx));
    assert_eq!(
        state(&view, cx),
        State::Failed {
            message: None,
            reason: FailureKind::NotLocal
        }
    );
    mark(&view, cx);
    assert!(open(&view, cx));
    assert!(marked(&view, cx), "the drawer was replaced");
}

#[gpui::test]
fn opening_during_a_scan_neither_cancels_nor_restarts_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    let (advance, wait) = mpsc::channel::<()>();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_scan(
                &SLOT,
                move |job| {
                    *job.progress().lock().unwrap() = Some(Step {
                        done: 1,
                        phase: Phase::Docker,
                        total: 4,
                    });
                    let _ = wait.recv();
                    if job.cancel_flag().load(Ordering::Acquire) {
                        return Err(ScanError::Cancelled);
                    }
                    Ok(offered())
                },
                window,
                cx,
            );
        })
    });
    tick_until(cx, |cx| {
        matches!(state(&view, cx), State::Scanning { step: Some(_) })
    });
    assert_eq!(
        state(&view, cx),
        State::Scanning {
            step: Some(Step {
                done: 1,
                phase: Phase::Docker,
                total: 4
            })
        }
    );
    mark(&view, cx);

    assert!(open(&view, cx));
    assert!(marked(&view, cx));
    advance.send(()).unwrap();
    tick_until(cx, |cx| matches!(state(&view, cx), State::Report { .. }));
    // It finished: nothing cancelled it.
    let State::Report { report, .. } = state(&view, cx) else {
        panic!("{:?}", state(&view, cx));
    };
    assert!(!report.nothing_to_clean);
}

#[gpui::test]
fn opening_during_a_removal_neither_cancels_nor_replaces_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    let (advance, wait) = mpsc::channel::<()>();
    let item = offered().report.items()[1].clone();
    let step = RemoveProgress {
        command: None,
        done: 1,
        item: item.clone(),
        total: 4,
    };
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_removal(
                &REMOVAL,
                Selection::default(),
                move |_, job| {
                    *job.progress().lock().unwrap() = Some(step);
                    let _ = wait.recv();
                    let mut outcome = Outcome::default();
                    if job.cancel_flag().load(Ordering::Acquire) {
                        outcome.skipped.push(Skipped {
                            item,
                            reason: Reason::Cancelled,
                        });
                    }
                    outcome
                },
                Wire::LIVE,
                window,
                cx,
            );
        })
    });
    let removing = State::Removing {
        command: None,
        current: Some(ItemRef {
            kind: ItemKind::Cache,
            name: "/w/lib/target".into(),
        }),
        done: 1,
        stage: RemovalStage::Items,
        total: 4,
    };
    tick_until(cx, |cx| state(&view, cx) == removing);
    mark(&view, cx);

    assert!(open(&view, cx));
    assert!(marked(&view, cx));
    assert_eq!(state(&view, cx), removing);
    advance.send(()).unwrap();
    tick_until(cx, |cx| {
        state_of(&view, cx, |drawer| drawer.summary.is_some())
    });
    // Nothing was cancelled: the removal skipped nothing.
    assert_eq!(
        state_of(&view, cx, |drawer| drawer
            .summary
            .as_ref()
            .unwrap()
            .skipped
            .len()),
        0
    );
}

#[gpui::test]
fn the_worktrees_stage_reads_as_removing(cx: &mut TestAppContext) {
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
    tick_until(cx, |cx| {
        matches!(
            state(&view, cx),
            State::Removing {
                stage: RemovalStage::Worktrees,
                done: 1,
                ..
            }
        )
    });
    let State::Removing { current, total, .. } = state(&view, cx) else {
        panic!("not removing");
    };
    assert_eq!(total, 1);
    assert_eq!(current.unwrap().kind, ItemKind::Workspace);
    mark(&view, cx);
    assert!(open(&view, cx));
    assert!(marked(&view, cx));
}

#[gpui::test]
fn a_finished_scan_reads_as_its_report_and_a_removal_adds_what_it_did(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    let State::Report {
        last_removal,
        report,
    } = state(&view, cx)
    else {
        panic!("no report");
    };
    assert!(last_removal.is_none());
    assert!(!report.nothing_to_clean);
    // The same lines as the drawer's, and the same totals.
    let drawn = state_of(&view, cx, |drawer| drawer.listing().unwrap().groups.clone());
    for (kind, count, total) in [
        (
            rows::Kind::Worktrees,
            report.worktrees.count,
            report.worktrees.total,
        ),
        (rows::Kind::Caches, report.caches.count, report.caches.total),
        (
            rows::Kind::Docker,
            report.docker.group.count,
            report.docker.group.total,
        ),
    ] {
        let group = only(&drawn, kind);
        assert_eq!(group.lines.len(), count, "{kind:?}");
        let shown = group.total.map(|total| (total.at_least, total.bytes));
        assert_eq!(
            shown,
            total.map(|total| (total.at_least, total.bytes)),
            "{kind:?}"
        );
    }

    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.cleanup_drawer.as_mut().unwrap().summary = Some(Summary::new(
                Freed {
                    at_least: true,
                    bytes: 7,
                    up_to: false,
                },
                Default::default(),
                vec![("a".into(), "b".into())],
                vec!["c".into(), "d".into()],
            ));
        })
    });
    let State::Report { last_removal, .. } = state(&view, cx) else {
        panic!("no report");
    };
    let removed = last_removal.unwrap();
    assert_eq!((removed.freed.bytes, removed.freed.exact), (7, false));
    assert!(removed.at_least && !removed.up_to);
    assert_eq!((removed.skipped, removed.pending), (1, 2));
}
