use super::*;
use crate::cleanup::{Changed, Freed, Outcome, Reason, RemoveProgress, Selection, Skipped};
use removal::{Removal, Wire};
use std::sync::mpsc;

/// What a fake removal reports: the second and third of `offered`'s items
/// went, the volume was in use again.
fn outcome() -> Outcome {
    let items = offered().report.items();
    let volume = items
        .iter()
        .find(|item| rows::label(item.target()) == "Volume pgdata")
        .unwrap()
        .clone();
    Outcome {
        by_group: Default::default(),
        done: items[1..3].to_vec(),
        free_kib: None,
        freed: Freed {
            at_least: true,
            bytes: 3 << 20,
            up_to: false,
        },
        skipped: vec![Skipped {
            item: volume,
            reason: Reason::Changed(Changed::NoLongerDangling),
        }],
        workspaces: Vec::new(),
    }
}

pub(super) fn start(
    view: &Entity<HerdrWindow>,
    slot: &'static Slot,
    run: impl FnOnce(Selection, &Job<'_, Option<RemoveProgress>>) -> Outcome + Send + 'static,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_removal(slot, Selection::default(), run, Wire::LIVE, window, cx);
        })
    });
}

pub(super) fn state<T>(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    read: impl FnOnce(&CleanupDrawer) -> T,
) -> T {
    view.read_with(cx, |view, _| read(view.cleanup_drawer.as_ref().unwrap()))
}

#[gpui::test]
fn delete_asks_first_and_cancelling_removes_nothing(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    assert!(cx.debug_bounds("cleanup-delete").is_some());
    assert!(cx.debug_bounds("cleanup-confirm").is_none());

    click_on(cx, "cleanup-delete");
    draw(cx);
    assert!(state(&view, cx, |drawer| drawer.confirming));
    assert!(state(&view, cx, |drawer| drawer.removal.is_none()));
    assert!(cx.debug_bounds("cleanup-confirm").is_some());
    // No volume is ticked, so no warning about them.
    assert!(cx.debug_bounds("cleanup-confirm-volumes").is_none());

    click_on(cx, "cleanup-confirm-cancel");
    draw(cx);
    assert!(cx.debug_bounds("cleanup-confirm").is_none());
    assert!(state(&view, cx, |drawer| {
        !drawer.confirming && drawer.removal.is_none() && drawer.notice.is_none()
    }));
    // The same things stay ticked.
    assert_eq!(ticked_labels(&view, cx).len(), 4);
}

#[gpui::test]
fn a_ticked_volume_adds_the_red_warning(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    let item = state(&view, cx, |drawer| {
        item_of(drawer.listing().unwrap(), "Volume pgdata")
    });
    click_on(
        cx,
        Box::leak(format!("cleanup-check-{item}").into_boxed_str()),
    );
    draw(cx);
    assert!(ticked_labels(&view, cx).contains(&"Volume pgdata".to_owned()));

    click_on(cx, "cleanup-delete");
    draw(cx);
    assert!(cx.debug_bounds("cleanup-confirm-volumes").is_some());
}

#[gpui::test]
fn the_group_box_ticks_its_items_without_folding_the_group(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    click_on(cx, "cleanup-group-docker-check");
    draw(cx);
    let labels = ticked_labels(&view, cx);
    assert!(labels.contains(&"Volume pgdata".to_owned()));
    assert!(labels.contains(&"db".to_owned()));
    assert!(state(&view, cx, |drawer| drawer.collapsed.is_empty()));
}

#[gpui::test]
fn confirming_off_this_machine_starts_nothing(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    click_on(cx, "cleanup-delete");
    draw(cx);
    click_on(cx, "cleanup-confirm-delete");
    draw(cx);
    // The fixture is not the local daemon's session.
    assert!(state(&view, cx, |drawer| drawer.removal.is_none()));
    assert!(state(&view, cx, |drawer| drawer.notice.is_some()));
    assert!(cx.debug_bounds("cleanup-notice").is_some());
    assert!(cx.debug_bounds("cleanup-confirm").is_none());
}

#[gpui::test]
fn the_button_and_boxes_lock_while_it_runs_then_the_result_shows(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    let (advance, wait) = mpsc::channel::<()>();
    let (finish, end) = mpsc::channel::<()>();
    let step = |done| RemoveProgress {
        command: None,
        done,
        item: offered().report.items()[done].clone(),
        total: 4,
    };
    start(
        &view,
        &REMOVAL,
        move |_, job| {
            *job.progress().lock().unwrap() = Some(step(1));
            let _ = wait.recv();
            let _ = end.recv();
            outcome()
        },
        cx,
    );
    tick_until(cx, |cx| {
        state(&view, cx, |drawer| match &drawer.removal {
            Some(Removal::Running { progress, .. }) => progress.lock().unwrap().is_some(),
            _ => false,
        })
    });
    draw(cx);
    for selector in ["cleanup-pulse", "cleanup-progress", "cleanup-progress-fill"] {
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
    // The running row's pulse is the one repeating animation.
    assert!(cx.debug_bounds("cleanup-spinner").is_none());
    assert!(REMOVAL.is_taken(), "a scan cannot start meanwhile");
    let (label, _) = removal::removing(Some(&step(1)));
    assert_eq!(label, "Removing /w/lib/target (2/4)");

    // Locked: the button asks nothing and the boxes tick nothing.
    let before = ticked_labels(&view, cx);
    click_on(cx, "cleanup-delete");
    let lib = state(&view, cx, |drawer| {
        item_of(drawer.listing().unwrap(), "/w/lib/target")
    });
    view.update(cx, |view, cx| view.toggle_cleanup_item(lib, cx));
    view.update(cx, |view, cx| {
        view.toggle_cleanup_group_ticks(rows::Kind::Docker, cx)
    });
    assert!(state(&view, cx, |drawer| !drawer.confirming));
    assert_eq!(ticked_labels(&view, cx), before);
    // Nor can a second removal start under the same slot.
    start(&view, &REMOVAL, |_, _| Outcome::default(), cx);
    assert!(state(&view, cx, |drawer| drawer.notice.is_some()));

    advance.send(()).unwrap();
    finish.send(()).unwrap();
    tick_until(cx, |cx| state(&view, cx, |drawer| drawer.summary.is_some()));
    draw(cx);
    assert!(state(&view, cx, |drawer| drawer.removal.is_none()));
    assert!(!REMOVAL.is_taken());
    // The drawer scans again rather than patching the report; off this
    // machine that says so, beside what was done.
    assert!(cx.debug_bounds("cleanup-failure").is_some());
    for selector in ["cleanup-summary", "cleanup-freed", "cleanup-stayed"] {
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
    state(&view, cx, |drawer| {
        let summary = drawer.summary.as_ref().unwrap();
        assert_eq!(summary.freed_text(), "\u{2265} 3.0 MiB");
        assert_eq!(
            summary.skipped,
            [("Volume pgdata".to_owned(), "It is in use again".to_owned())]
        );
        assert!(summary.requested.is_empty());
    });
}

#[gpui::test]
fn closing_the_drawer_hides_a_removal_and_stop_cancels_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    let (started, running) = mpsc::channel::<()>();
    let (seen, observed) = mpsc::channel::<bool>();
    start(
        &view,
        &REMOVAL,
        move |_, job| {
            let _ = started.send(());
            let deadline = Instant::now() + Duration::from_secs(10);
            while !job.cancel_flag().load(Ordering::Acquire) && Instant::now() < deadline {
                std::thread::yield_now();
            }
            let _ = seen.send(job.cancel_flag().load(Ordering::Acquire));
            Outcome::default()
        },
        cx,
    );
    running.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(observed.try_recv().is_err(), "not cancelled while open");

    cx.update(|_, cx| view.update(cx, |view, cx| view.close_cleanup_drawer(cx)));
    assert!(observed.try_recv().is_err(), "hiding cancelled the removal");
    cx.update(|_, cx| view.update(cx, |view, cx| view.stop_cleanup(cx)));
    assert!(observed.recv_timeout(Duration::from_secs(10)).unwrap());
    let deadline = Instant::now() + Duration::from_secs(10);
    while REMOVAL.is_taken() {
        assert!(Instant::now() < deadline, "the slot was not freed");
        std::thread::yield_now();
    }
}

#[gpui::test]
fn confirming_runs_exactly_what_is_ticked_and_nothing_before(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            crate::merged_cleanup::tests::merged_window(view);
            view.live.local_daemon_peer = true;
        })
    });
    open_offered(&view, &SLOT, cx);
    let (given, received) = mpsc::channel::<Vec<String>>();
    let (release, wait) = mpsc::channel::<()>();
    click_on(cx, "cleanup-delete");
    assert!(received.try_recv().is_err(), "asking removes nothing");

    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.confirm_cleanup_removal_with(
                &REMOVAL,
                move |selection, _| {
                    let labels = selection
                        .items()
                        .iter()
                        .map(|item| rows::label(item.target()))
                        .collect();
                    let _ = given.send(labels);
                    let _ = wait.recv();
                    Outcome::default()
                },
                Wire::LIVE,
                window,
                cx,
            );
        })
    });
    let labels = received.recv_timeout(Duration::from_secs(10)).unwrap();
    // The ticked ones, less the workspace this fixture's daemon does not
    // have, which is left out and reported as changed.
    assert_eq!(
        labels,
        ["/w/lib/target", "Image sha256:aaaaa", "Build cache"]
    );
    // Close before the removal ends, so no scan of this machine follows.
    cx.update(|_, cx| view.update(cx, |view, cx| view.close_cleanup_drawer(cx)));
    release.send(()).unwrap();
}

#[gpui::test]
fn a_removal_that_could_not_start_is_still_told_after_the_scan_that_follows(
    cx: &mut TestAppContext,
) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    // The slot is held, as by a scan in another window.
    let (release, wait) = mpsc::channel::<()>();
    start(
        &view,
        &REMOVAL,
        move |_, _| {
            let _ = wait.recv();
            Outcome::default()
        },
        cx,
    );
    start(&view, &REMOVAL, |_, _| Outcome::default(), cx);
    assert!(state(&view, cx, |drawer| drawer.notice.is_some()));
    // A scan replaces the drawer, which keeps the notice with it.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_scan(&SLOT, |_| Ok(offered()), window, cx);
        })
    });
    draw(cx);
    assert!(state(&view, cx, |drawer| drawer.notice.is_some()));
    assert!(cx.debug_bounds("cleanup-notice").is_some());
    let _ = release.send(());
}

#[test]
fn a_removal_that_stopped_says_items_may_be_gone_and_does_not_say_scan() {
    let stopped = Failure::removal(background_run::Error::Stopped).text();
    assert!(stopped.contains("may already have been deleted"));
    assert!(!stopped.contains("scan"));
    assert!(
        !Failure::removal(background_run::Error::AlreadyRunning)
            .text()
            .contains("A scan is still")
    );
    // A scan's own wording is unchanged.
    assert_eq!(
        Failure::from(background_run::Error::Stopped).text(),
        "The scan stopped unexpectedly."
    );
}
