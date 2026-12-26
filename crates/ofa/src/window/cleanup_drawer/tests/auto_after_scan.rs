//! "Delete automatically after a scan": it acts once, on a scan the person
//! at the computer started and still looks at, only while the config asks
//! for it and the consent record arms it; Cancel, "Review instead" and
//! putting the drawer away stop the countdown, and its end checks again.
use super::*;
use crate::{
    cleanup::{Outcome, RemoveProgress, Selection, auto::AUTO_AFTER_SCAN_SECS},
    config::AutoScopes,
    housekeeping::{
        self, Trigger, run,
        state::{Found, Read, State},
    },
};
use auto::{AUTO_REMOVAL, AutoNote, CONSENT, PICK_DELAY};
use removal::{Removal, Requester};
use std::sync::mpsc;

fn update<T>(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut HerdrWindow, &mut Window, &mut Context<HerdrWindow>) -> T,
) -> T {
    cx.update(|window, cx| view.update(cx, |view, cx| f(view, window, cx)))
}

fn read<T>(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&CleanupDrawer) -> T,
) -> T {
    view.read_with(cx, |view, _| f(view.cleanup_drawer.as_ref().unwrap()))
}

/// Consent as Settings records it once the person confirmed after-scan.
fn arm() {
    let mut state = State::default();
    let scopes = AutoScopes {
        after_scan: true,
        ..AutoScopes::default()
    };
    state.grant_settings(scopes, chrono::Utc::now());
    record(Found::Ok, state);
}

/// The consent record reads as `found`, holding `state`.
fn record(found: Found, state: State) {
    CONSENT.with(|consent| *consent.borrow_mut() = Some(Read { found, state }));
}

/// The drawer's note on the automatic run, as its text.
fn note(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<String> {
    read(view, cx, |drawer| {
        drawer.auto_note.as_ref().map(AutoNote::text)
    })
}

/// A window on this machine's daemon with after-scan on in its config,
/// whose automatic removal hands its labels to the receiver and reports
/// them all removed.
fn window_on<'a>(
    cx: &'a mut TestAppContext,
    removal: &'static Slot,
) -> (
    Entity<HerdrWindow>,
    &'a mut VisualTestContext,
    mpsc::Receiver<Vec<String>>,
) {
    let (view, cx) = drawer_window(cx);
    update(&view, cx, |view, _, _| {
        crate::merged_cleanup::tests::merged_window(view);
        view.live.local_daemon_peer = true;
        view.config.cleanup.auto_after_scan = true;
    });
    let (given, received) = mpsc::channel();
    let run = move |selection: Selection, _: &Job<'_, Option<RemoveProgress>>| {
        let labels = selection
            .items()
            .iter()
            .map(|item| rows::label(item.target()))
            .collect();
        let _ = given.send(labels);
        Outcome {
            done: selection.items().to_vec(),
            ..Outcome::default()
        }
    };
    AUTO_REMOVAL.with(|seam| *seam.borrow_mut() = Some((removal, Box::new(run))));
    (view, cx, received)
}

/// [`offered`] scanned under `slot` for `origin`, until its list shows.
fn scan_for(
    view: &Entity<HerdrWindow>,
    slot: &'static Slot,
    origin: ScanOrigin,
    cx: &mut VisualTestContext,
) {
    update(view, cx, |view, window, cx| {
        view.start_cleanup_scan(slot, |_| Ok(offered()), window, cx);
        // Before the result lands, which only this thread applies.
        view.cleanup_drawer.as_mut().unwrap().origin = origin;
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.listing().is_some())
        })
    });
    cx.run_until_parked();
}

fn wait(cx: &mut VisualTestContext, seconds: u64) {
    for _ in 0..seconds {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
}

/// The seconds left of an automatic countdown after a scan, while one runs.
fn after_scan_left(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<u64> {
    view.read_with(cx, |view, _| {
        match view.cleanup_drawer.as_ref()?.removal.as_ref()? {
            Removal::Pending(pending)
                if pending.requester == Requester::Auto(Trigger::AfterScan) =>
            {
                Some(pending.starts_in)
            }
            _ => None,
        }
    })
}

/// Hides the drawer while its removal runs, so the scan after it waits
/// until the drawer shows again: a scan here would read this machine's
/// disks, under the slot every window shares.
fn put_away_while_removing(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    assert!(read(view, cx, CleanupDrawer::busy), "the removal runs");
    update(view, cx, |view, _, cx| {
        view.leave_cleanup_drawer(Leave::MakeRoom, cx)
    });
}

/// The records of finished automatic runs, taken.
fn records() -> Vec<(housekeeping::Outcome, housekeeping::JobResult)> {
    run::take_pending()
        .into_iter()
        .filter(|record| record.trigger == Trigger::AfterScan)
        .map(|record| (record.outcome, record.result))
        .collect()
}

/// What an automatic run may delete of [`offered`]: the cache with no
/// pane in its project, never the one under a pane, the container, the
/// volume or the prune.
fn assert_safe(labels: &[String]) {
    assert!(
        labels.iter().any(|label| label == "/w/lib/target"),
        "{labels:?}"
    );
    for kept in ["/w/app/target", "db", "pgdata"] {
        assert!(
            !labels.iter().any(|label| label.contains(kept)),
            "{labels:?}"
        );
    }
}

#[gpui::test]
fn a_scan_the_person_started_counts_down_once_then_removes_the_pick(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    assert_eq!(after_scan_left(&view, cx), Some(AUTO_AFTER_SCAN_SECS));
    let ticked = ticked_labels(&view, cx);
    assert_safe(&ticked);
    // The countdown claims as the automatic run.
    assert_eq!(
        run::active().and_then(|run| run.trigger),
        Some(Trigger::AfterScan)
    );
    wait(cx, AUTO_AFTER_SCAN_SECS);
    put_away_while_removing(&view, cx);
    let mut labels = received.recv_timeout(Duration::from_secs(10)).unwrap();
    labels.sort();
    // The workspace worktree goes through the daemon, not this removal.
    let mut ticked: Vec<String> = ticked.into_iter().filter(|label| label != "done").collect();
    ticked.sort();
    assert_eq!(labels, ticked);
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.summary.is_some())
        })
    });
    let [(housekeeping::Outcome::Done, housekeeping::JobResult::Files { removed, .. })] =
        records()[..]
    else {
        panic!("one finished run is recorded");
    };
    assert_eq!(removed, labels.len());
    // Once, and a drawer put away forfeits any later run.
    assert_eq!(read(&view, cx, |drawer| drawer.origin), ScanOrigin::Rescan);
    assert!(received.try_recv().is_err());
}

#[gpui::test]
fn a_scan_the_command_line_the_phone_or_the_app_started_deletes_nothing(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    for origin in [ScanOrigin::Control, ScanOrigin::Phone, ScanOrigin::Rescan] {
        scan_for(&view, &SLOT, origin, cx);
        assert_eq!(after_scan_left(&view, cx), None, "{origin:?}");
        assert!(
            read(&view, cx, |drawer| drawer.ai_pick.is_none()),
            "{origin:?}"
        );
        // Looking at its report blocks nothing.
        assert!(run::active().is_none(), "{origin:?}");
    }
    wait(cx, AUTO_AFTER_SCAN_SECS);
    assert!(received.try_recv().is_err());
    assert!(records().is_empty());
}

#[gpui::test]
fn without_consent_or_with_the_setting_off_nothing_is_picked(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    // On in the config, never confirmed: not armed.
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    assert_eq!(after_scan_left(&view, cx), None);
    assert!(run::active().is_none());
    // Armed, but off in the config.
    arm();
    update(&view, cx, |view, _, _| {
        view.config.cleanup.auto_after_scan = false;
    });
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    assert_eq!(after_scan_left(&view, cx), None);
    assert!(run::active().is_none());
    wait(cx, AUTO_AFTER_SCAN_SECS);
    assert!(received.try_recv().is_err());
}

#[gpui::test]
fn cancel_stops_the_countdown_and_clears_the_ticks(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    std::thread::sleep(SLIDE + Duration::from_millis(60));
    draw(cx);
    click_on(cx, "cleanup-phone-cancel");
    assert_eq!(after_scan_left(&view, cx), None);
    assert!(ticked_labels(&view, cx).is_empty());
    wait(cx, AUTO_AFTER_SCAN_SECS);
    assert!(received.try_recv().is_err());
    assert!(run::active().is_none());
    assert!(matches!(
        records()[..],
        [(housekeeping::Outcome::Cancelled, _)]
    ));
}

#[gpui::test]
fn review_instead_stops_the_countdown_and_keeps_the_ticks(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    let ticked = ticked_labels(&view, cx);
    std::thread::sleep(SLIDE + Duration::from_millis(60));
    draw(cx);
    click_on(cx, "cleanup-auto-review");
    assert_eq!(after_scan_left(&view, cx), None);
    assert_eq!(ticked_labels(&view, cx), ticked);
    wait(cx, AUTO_AFTER_SCAN_SECS);
    assert!(received.try_recv().is_err());
    assert!(matches!(
        records()[..],
        [(housekeeping::Outcome::Cancelled, _)]
    ));
}

#[gpui::test]
fn closing_the_drawer_or_making_room_cancels_the_countdown(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    update(&view, cx, |view, _, cx| view.close_cleanup_drawer(cx));
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_none()));

    // Another drawer taking its place does not hide it, as it does a phone's.
    AUTO_REMOVAL.with(|seam| assert!(seam.borrow().is_none()));
    let (given, again) = mpsc::channel::<Vec<String>>();
    let run = move |_: Selection, _: &Job<'_, Option<RemoveProgress>>| {
        let _ = given.send(Vec::new());
        Outcome::default()
    };
    AUTO_REMOVAL.with(|seam| *seam.borrow_mut() = Some((&REMOVAL, Box::new(run))));
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    assert!(after_scan_left(&view, cx).is_some());
    update(&view, cx, |view, _, cx| {
        view.leave_cleanup_drawer(Leave::MakeRoom, cx);
    });
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_none()));

    wait(cx, AUTO_AFTER_SCAN_SECS);
    assert!(received.try_recv().is_err());
    assert!(again.try_recv().is_err());
    assert!(run::active().is_none());
    let cancelled = records()
        .iter()
        .filter(|(outcome, _)| *outcome == housekeeping::Outcome::Cancelled)
        .count();
    assert_eq!(cancelled, 2);
}

#[gpui::test]
fn a_scan_put_away_before_it_finished_deletes_nothing_when_shown_again(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    update(&view, cx, |view, window, cx| {
        view.start_cleanup_scan(&SLOT, |_| Ok(offered()), window, cx);
        view.cleanup_drawer.as_mut().unwrap().origin = ScanOrigin::User;
        view.close_cleanup_drawer(cx);
        // The phone shows it again before the scan ends, so it ends shown.
        view.control_open_cleanup(ScanOrigin::Phone, window, cx);
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.visible && drawer.listing().is_some())
        })
    });
    cx.run_until_parked();
    assert_eq!(after_scan_left(&view, cx), None);
    assert!(read(&view, cx, |drawer| drawer.ai_pick.is_none()));
    wait(cx, AUTO_AFTER_SCAN_SECS);
    assert!(received.try_recv().is_err());
}

#[gpui::test]
fn a_pane_opened_in_a_picked_project_during_the_countdown_is_skipped(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    assert!(after_scan_left(&view, cx).is_some());
    update(&view, cx, |view, _, _| {
        let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
        let workspace_id = snapshot.workspaces[0].workspace_id.clone();
        snapshot
            .panes
            .push(herdr_client::protocol::ClientShellPane {
                pane_id: "opened".into(),
                tab_id: format!("{workspace_id}:opened"),
                workspace_id,
                label: None,
                cwd: Some("/w/lib/src".into()),
                foreground_cwd: None,
                focused: false,
                right_click_passthrough: false,
            });
        view.live.snapshot = Some(Arc::new(snapshot));
    });
    wait(cx, AUTO_AFTER_SCAN_SECS);
    put_away_while_removing(&view, cx);
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.summary.is_some())
        })
    });
    let labels = received.try_recv().unwrap_or_default();
    assert!(
        !labels.iter().any(|label| label == "/w/lib/target"),
        "{labels:?}"
    );
    let skipped = read(&view, cx, |drawer| {
        drawer.summary.as_ref().unwrap().skipped.clone()
    });
    assert!(skipped.iter().any(|(label, _)| label == "/w/lib/target"));
}

#[gpui::test]
fn turned_off_during_the_countdown_nothing_goes(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    assert!(after_scan_left(&view, cx).is_some());
    // A Settings save reloads the config: the countdown stops at once.
    update(&view, cx, |view, _, cx| {
        view.config.cleanup.auto_after_scan = false;
        view.auto_cleanup_config_changed(true, cx);
    });
    assert_eq!(after_scan_left(&view, cx), None);
    assert!(run::active().is_none());
    assert!(matches!(
        records()[..],
        [(housekeeping::Outcome::Cancelled, _)]
    ));
    assert_eq!(note(&view, cx), Some(AutoNote::TurnedOff.text()));
    wait(cx, AUTO_AFTER_SCAN_SECS);
    assert!(received.try_recv().is_err());
}

#[gpui::test]
fn a_config_that_fails_to_reload_stops_the_countdown(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    assert!(after_scan_left(&view, cx).is_some());
    // The old config, flag on, stays in effect; the setting is not known.
    update(&view, cx, |view, _, cx| {
        view.auto_cleanup_config_changed(false, cx)
    });
    assert_eq!(after_scan_left(&view, cx), None);
    assert_eq!(note(&view, cx), Some(AutoNote::ConfigUnread.text()));
    wait(cx, AUTO_AFTER_SCAN_SECS);
    assert!(received.try_recv().is_err());
}

#[gpui::test]
fn consent_withdrawn_before_the_countdown_ends_deletes_nothing(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    assert!(after_scan_left(&view, cx).is_some());
    record(Found::Ok, State::default());
    wait(cx, AUTO_AFTER_SCAN_SECS);
    assert!(received.try_recv().is_err());
    assert_eq!(after_scan_left(&view, cx), None);
    assert!(run::active().is_none());
    assert_eq!(note(&view, cx), Some(AutoNote::NotArmed.text()));
    assert!(matches!(
        records()[..],
        [(housekeeping::Outcome::Cancelled, _)]
    ));
}

#[gpui::test]
fn a_consent_record_unreadable_at_the_countdown_end_deletes_nothing(cx: &mut TestAppContext) {
    for found in [Found::Bad, Found::OtherVersion, Found::Unreadable] {
        static SLOT: Slot = Slot::new();
        static REMOVAL: Slot = Slot::new();
        let (view, cx, received) = window_on(cx, &REMOVAL);
        arm();
        scan_for(&view, &SLOT, ScanOrigin::User, cx);
        assert!(after_scan_left(&view, cx).is_some(), "{found:?}");
        // Whatever it held: only this version's readable file consents.
        let armed = CONSENT.with(|consent| consent.borrow().clone().unwrap().state);
        record(found, armed);
        wait(cx, AUTO_AFTER_SCAN_SECS);
        assert!(received.try_recv().is_err(), "{found:?}");
        assert!(run::active().is_none(), "{found:?}");
        assert_eq!(note(&view, cx), Some(AutoNote::ConsentUnread.text()));
        update(&view, cx, |view, _, cx| view.close_cleanup_drawer(cx));
    }
}

#[gpui::test]
fn a_countdown_that_cannot_start_says_why_and_clears_the_ai_ticks(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    // Under test a countdown with no removal to run is refused.
    AUTO_REMOVAL.with(|seam| seam.borrow_mut().take());
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    assert_eq!(after_scan_left(&view, cx), None);
    assert!(ticked_labels(&view, cx).is_empty());
    let shown = note(&view, cx).unwrap();
    assert!(
        shown.starts_with("Automatic clean up did not start: "),
        "{shown}"
    );
    assert!(run::active().is_none());
    drop(received);
}

#[gpui::test]
fn ticking_by_hand_while_the_ai_picks_skips_the_automatic_run(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    PICK_DELAY.with(|delay| delay.set(Some(Duration::from_secs(60))));
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    assert!(read(&view, cx, |drawer| matches!(
        drawer.ai_pick,
        Some(AiPickState::Running)
    )));
    let item = read(&view, cx, |drawer| {
        item_of(drawer.listing().unwrap(), "/w/lib/target")
    });
    update(&view, cx, |view, _, cx| view.toggle_cleanup_item(item, cx));
    let chosen = ticked_labels(&view, cx);
    cx.executor().advance_clock(Duration::from_secs(61));
    cx.run_until_parked();
    assert_eq!(after_scan_left(&view, cx), None);
    assert_eq!(ticked_labels(&view, cx), chosen);
    assert_eq!(note(&view, cx), Some(AutoNote::HandPicked.text()));
    assert!(run::active().is_none());
    wait(cx, AUTO_AFTER_SCAN_SECS);
    assert!(received.try_recv().is_err());
}

#[gpui::test]
fn a_cap_nothing_fits_under_says_nothing_is_safe_to_delete(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm();
    // No item fits under a cap of nothing; the byte cap itself is tested
    // on `auto::plan`.
    update(&view, cx, |view, _, _| view.config.cleanup.auto_max_gib = 0);
    scan_for(&view, &SLOT, ScanOrigin::User, cx);
    assert_eq!(after_scan_left(&view, cx), None);
    assert_eq!(note(&view, cx), Some(AutoNote::NothingSafe.text()));
    assert!(run::active().is_none());
    std::thread::sleep(SLIDE + Duration::from_millis(60));
    draw(cx);
    assert!(cx.debug_bounds("cleanup-auto-note").is_some());
    wait(cx, AUTO_AFTER_SCAN_SECS);
    assert!(received.try_recv().is_err());
}
