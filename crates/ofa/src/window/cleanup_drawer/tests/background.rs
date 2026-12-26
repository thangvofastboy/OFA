//! Closing, Escape, another drawer or another device hide a drawer that
//! runs something; only Stop cancels it, and every way of opening the drawer
//! shows the hidden one again.
use super::*;
use crate::{
    cleanup::{Outcome, RemoveProgress, Selection, SystemEntry},
    housekeeping::{
        JobKind, Trigger,
        run::{self, Phase, Start, take_pending},
    },
};
use removal::{Removal, Stage, Wire};
use std::sync::{atomic::Ordering, mpsc};

fn hidden(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| {
        view.cleanup_drawer.is_some() && view.shown_cleanup_drawer().is_none()
    })
}

fn shown(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| view.shown_cleanup_drawer().is_some())
}

/// A shown drawer whose scan runs; the flag goes up if it is cancelled.
fn scanning(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Arc<AtomicBool> {
    cx.update(|_, cx| view.update(cx, |view, _| view.seed_cleanup_scanning()))
}

fn update(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut HerdrWindow, &mut Window, &mut Context<HerdrWindow>),
) {
    cx.update(|window, cx| view.update(cx, |view, cx| f(view, window, cx)));
}

#[gpui::test]
fn closing_during_a_scan_hides_it_and_cancels_nothing(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let cancelled = scanning(&view, cx);
    update(&view, cx, |view, _, cx| view.close_cleanup_drawer(cx));
    draw(cx);
    assert!(hidden(&view, cx));
    assert!(cx.debug_bounds("cleanup-drawer").is_none());
    assert!(!cancelled.load(Ordering::Acquire));
}

#[gpui::test]
fn escape_hides_a_scan_and_gives_the_keyboard_back(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    let (release, hold) = mpsc::channel::<()>();
    update(&view, cx, |view, window, cx| {
        view.start_cleanup_scan(
            &SLOT,
            move |job| {
                let _ = hold.recv_timeout(Duration::from_secs(10));
                assert!(!job.cancelled(), "hiding cancelled the scan");
                Ok(offered())
            },
            window,
            cx,
        );
    });
    std::thread::sleep(SLIDE + Duration::from_millis(60));
    draw(cx);
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(hidden(&view, cx));
    assert!(cx.update(|window, cx| view.read(cx).focus.is_focused(window)));

    // It settles hidden; showing it again shows that report, unscanned.
    release.send(()).unwrap();
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            matches!(view.cleanup_drawer.as_ref().unwrap().scan, Scan::Done(_))
        })
    });
    let scan_id = view.read_with(cx, |view, _| view.cleanup_drawer.as_ref().unwrap().scan_id);
    update(&view, cx, |view, window, cx| {
        view.toggle_cleanup_drawer(window, cx)
    });
    assert!(shown(&view, cx));
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert!(drawer.listing().is_some());
        assert_eq!(drawer.scan_id, scan_id);
    });
}

#[gpui::test]
fn another_drawer_or_device_hides_a_scan(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let cancelled = scanning(&view, cx);
    update(&view, cx, |view, window, cx| {
        view.open_claude_drawer(window, cx);
    });
    assert!(hidden(&view, cx));
    assert!(view.read_with(cx, |view, _| view.claude_drawer.is_some()));

    update(&view, cx, |view, window, cx| {
        view.toggle_cleanup_drawer(window, cx)
    });
    assert!(shown(&view, cx));
    update(&view, cx, |view, window, cx| {
        view.open_orchestrator_popup(0.5, window, cx, |_, _| {});
    });
    assert!(hidden(&view, cx));

    update(&view, cx, |view, window, cx| {
        view.toggle_cleanup_drawer(window, cx)
    });
    assert!(shown(&view, cx));
    update(&view, cx, |view, _, cx| {
        let host = herdr_client::SavedHost {
            id: "b".into(),
            label: "b".into(),
            target: "user@b".into(),
            session: "default".into(),
            enabled: true,
        };
        view.reconcile_catalog(vec![host], Vec::new(), cx);
        assert!(view.select_endpoint("ssh:b", cx));
    });
    assert!(hidden(&view, cx));
    assert!(!cancelled.load(Ordering::Acquire));
}

#[gpui::test]
fn every_way_of_opening_shows_a_hidden_drawer_again(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let cancelled = scanning(&view, cx);
    update(&view, cx, |view, _, cx| view.close_cleanup_drawer(cx));
    // The right bar.
    update(&view, cx, |view, window, cx| {
        view.toggle_cleanup_drawer(window, cx)
    });
    assert!(shown(&view, cx));
    assert!(view.read_with(cx, |view, _| {
        view.cleanup_drawer.as_ref().unwrap().focus.is_some()
    }));

    // `ofa cleanup open` and the phone's open: opened, not open already, so
    // they keep their place.
    update(&view, cx, |view, _, cx| view.close_cleanup_drawer(cx));
    let already_open = cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.control_open_cleanup(ScanOrigin::Control, window, cx)
        })
    });
    assert!(!already_open);
    assert!(shown(&view, cx));
    let already_open = cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.control_open_cleanup(ScanOrigin::Control, window, cx)
        })
    });
    assert!(already_open);

    // Scan again on a hidden busy drawer shows it rather than replacing it.
    update(&view, cx, |view, _, cx| view.close_cleanup_drawer(cx));
    update(&view, cx, |view, window, cx| {
        view.scan_cleanup(ScanOrigin::User, window, cx)
    });
    assert!(shown(&view, cx));
    assert!(view.read_with(cx, |view, _| matches!(
        view.cleanup_drawer.as_ref().unwrap().scan,
        Scan::Running { .. }
    )));
    assert!(!cancelled.load(Ordering::Acquire));
}

#[gpui::test]
fn stop_cancels_a_scan_a_removal_and_worktrees(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let cancelled = scanning(&view, cx);
    // The slide-in starts with the first frame and times itself by the real clock.
    draw(cx);
    std::thread::sleep(SLIDE + Duration::from_millis(60));
    draw(cx);
    click_on(cx, "cleanup-stop");
    assert!(cancelled.load(Ordering::Acquire));

    let report = report(Docker::Unavailable(Unavailable::NotInstalled));
    let cancelled =
        cx.update(|_, cx| view.update(cx, |view, _| view.seed_cleanup_removing(&report)));
    update(&view, cx, |view, _, cx| view.stop_cleanup(cx));
    assert!(cancelled.load(Ordering::Acquire));

    let flag = update_stage(&view, cx);
    update(&view, cx, |view, _, cx| view.stop_cleanup(cx));
    assert!(flag.load(Ordering::Acquire));
}

/// Puts the drawer on a worktrees' stage and returns its cancel flag.
fn update_stage(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Arc<AtomicBool> {
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let stage = Stage::waiting();
            let flag = stage.flag();
            view.cleanup_drawer.as_mut().unwrap().removal = Some(Removal::Worktrees(stage));
            flag
        })
    })
}

#[gpui::test]
fn a_removal_settling_hidden_scans_nothing_until_shown(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    let (release, hold) = mpsc::channel::<()>();
    update(&view, cx, |view, window, cx| {
        view.start_cleanup_removal(
            &REMOVAL,
            Selection::default(),
            move |_, _: &Job<'_, Option<RemoveProgress>>| {
                let _ = hold.recv_timeout(Duration::from_secs(10));
                Outcome::default()
            },
            Wire::LIVE,
            window,
            cx,
        );
    });
    update(&view, cx, |view, _, cx| view.close_cleanup_drawer(cx));
    release.send(()).unwrap();
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer.as_ref().unwrap().summary.is_some()
        })
    });
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert!(!drawer.visible);
        assert!(drawer.removal.is_none());
        assert!(matches!(drawer.scan, Scan::Done(_)));
        assert!(drawer.claim.is_none());
    });

    // Shown again, the outdated report is scanned again, keeping the summary.
    // The fixture is not this machine's session, so that scan fails at once.
    update(&view, cx, |view, window, cx| {
        view.toggle_cleanup_drawer(window, cx)
    });
    view.read_with(cx, |view, _| {
        let drawer = view.shown_cleanup_drawer().unwrap();
        assert!(matches!(drawer.scan, Scan::Failed(Failure::NotLocal)));
        assert!(drawer.summary.is_some());
    });
}

#[gpui::test]
fn a_countdown_closed_by_the_user_is_cancelled_but_another_drawer_hides_it(
    cx: &mut TestAppContext,
) {
    let (view, cx) = drawer_window(cx);
    let mut report = report(Docker::Unavailable(Unavailable::NotInstalled));
    report.system.found = vec![SystemEntry::Journal(7 << 20)];
    cx.update(|_, cx| view.update(cx, |view, _| view.seed_cleanup_report(&report, &[])));
    update(&view, cx, |view, window, cx| {
        view.seed_cleanup_countdown(window, cx)
    });
    update(&view, cx, |view, window, cx| {
        view.open_claude_drawer(window, cx);
    });
    assert!(hidden(&view, cx));
    assert!(view.read_with(cx, |view, _| view.phone_starts_in().is_some()));

    update(&view, cx, |view, window, cx| {
        view.toggle_cleanup_drawer(window, cx)
    });
    assert!(shown(&view, cx));
    update(&view, cx, |view, _, cx| view.close_cleanup_drawer(cx));
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_none()));
    assert!(
        run::active().is_none(),
        "the countdown's claim went with it"
    );
}

#[gpui::test]
fn dropping_the_drawer_records_an_unsettled_automatic_run_cancelled(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let cancelled = scanning(&view, cx);
    let window_id = cx.update(|window, _| window.window_handle().window_id());
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let claim = run::claim(Start {
                host: None,
                kind: JobKind::Files,
                phase: Phase::Scanning,
                trigger: Some(Trigger::Schedule),
                window: window_id,
                window_title: "OFA".into(),
            });
            view.cleanup_drawer.as_mut().unwrap().claim = claim;
        })
    });
    update(&view, cx, |view, _, cx| view.close_cleanup_drawer(cx));
    assert!(take_pending().is_empty(), "hiding records nothing");
    // Closing the window drops its drawer, hidden or not.
    cx.update(|_, cx| view.update(cx, |view, _| view.cleanup_drawer = None));
    assert!(cancelled.load(Ordering::Acquire));
    let pending = take_pending();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].outcome, crate::housekeeping::Outcome::Cancelled);
    assert!(run::active().is_none());
}

/// The toasts the shown host holds, as title and body.
fn toasts(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Vec<(String, String)> {
    view.read_with(cx, |view, _| {
        view.endpoints[view.selected_endpoint]
            .toasts
            .entries
            .iter()
            .map(|(_, notice)| {
                (
                    notice.title.clone(),
                    notice.body.clone().unwrap_or_default(),
                )
            })
            .collect()
    })
}

#[gpui::test]
fn a_hidden_run_has_a_chip_that_shows_it_again_or_stops_it(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let cancelled = scanning(&view, cx);
    draw(cx);
    assert!(
        cx.debug_bounds("status-cleanup").is_none(),
        "no chip while shown"
    );
    update(&view, cx, |view, _, cx| view.close_cleanup_drawer(cx));
    draw(cx);
    click_on(cx, "status-cleanup");
    assert!(shown(&view, cx));
    draw(cx);
    assert!(cx.debug_bounds("status-cleanup").is_none());

    update(&view, cx, |view, _, cx| view.close_cleanup_drawer(cx));
    draw(cx);
    click_on(cx, "status-cleanup-stop");
    assert!(cancelled.load(Ordering::Acquire));
    assert!(
        hidden(&view, cx),
        "Stop on the chip does not open the drawer"
    );
}

#[gpui::test]
fn stopping_a_hidden_scan_says_nothing(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    update(&view, cx, |view, window, cx| {
        let job = |job: &Job<'_, _>| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !job.cancelled() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(cleanup::Error::Cancelled)
        };
        view.start_cleanup_scan(&SLOT, job, window, cx);
        view.close_cleanup_drawer(cx);
        view.stop_cleanup(cx);
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            matches!(view.cleanup_drawer.as_ref().unwrap().scan, Scan::Failed(_))
        })
    });
    assert!(toasts(&view, cx).is_empty());
}

#[gpui::test]
fn a_scan_settling_hidden_says_what_it_found(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    update(&view, cx, |view, window, cx| {
        view.start_cleanup_scan(&SLOT, |_| Ok(offered()), window, cx);
        view.close_cleanup_drawer(cx);
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            matches!(view.cleanup_drawer.as_ref().unwrap().scan, Scan::Done(_))
        })
    });
    let (count, size) = view.read_with(cx, |view, _| {
        let listing = view.cleanup_drawer.as_ref().unwrap().listing().unwrap();
        (listing.item_count(), listing.total_size().text())
    });
    let body = trf("Scan finished: {} items, {}", &[&count, &size]);
    assert!(
        toasts(&view, cx).contains(&(tr("Clean up").to_owned(), body)),
        "{:?}",
        toasts(&view, cx)
    );
    // Nothing is ticked for deletion on its own.
    assert!(hidden(&view, cx));
}

#[gpui::test]
fn a_scan_settling_shown_says_nothing(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    assert!(toasts(&view, cx).is_empty());
}

#[gpui::test]
fn a_removal_settling_hidden_says_what_it_freed(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    update(&view, cx, |view, window, cx| {
        view.start_cleanup_removal(
            &REMOVAL,
            Selection::default(),
            |_, _: &Job<'_, Option<RemoveProgress>>| Outcome::default(),
            Wire::LIVE,
            window,
            cx,
        );
        view.close_cleanup_drawer(cx);
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer.as_ref().unwrap().summary.is_some()
        })
    });
    let freed = view.read_with(cx, |view, _| {
        view.cleanup_drawer
            .as_ref()
            .unwrap()
            .summary
            .as_ref()
            .unwrap()
            .freed_text()
    });
    assert!(toasts(&view, cx).contains(&(tr("Clean up finished").to_owned(), freed)));
}
