//! A scheduled clean up's own entry point: it starts only on this
//! machine's verified daemon, in a hidden holder that takes no focus and
//! closes no other drawer, never over a drawer that shows or runs. It
//! deletes only while the schedule is on and armed, read again when its
//! countdown ends, only what `auto::plan` picks and revalidation keeps,
//! after a countdown its dry-run notice announces, and records the run.
use super::*;
use crate::window::cleanup_drawer::scheduled::Refused;
use crate::{
    cleanup::{Outcome, RemoveProgress, Selection},
    config::AutoScopes,
    housekeeping::{
        self, Trigger, run,
        state::{Found, Read, State},
    },
};
use auto::{AUTO_REMOVAL, CONSENT};
use removal::{Removal, Requester};
use std::sync::mpsc;

/// The countdown the tests set: the shortest `auto_delay_secs`.
pub(super) const DELAY: u64 = 10;

pub(super) fn update<T>(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut HerdrWindow, &mut Window, &mut Context<HerdrWindow>) -> T,
) -> T {
    cx.update(|window, cx| view.update(cx, |view, cx| f(view, window, cx)))
}

pub(super) fn wait(cx: &mut VisualTestContext, seconds: u64) {
    for _ in 0..seconds {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
}

/// The consent record arms `scopes`, as Settings records a confirm.
pub(super) fn arm(scopes: AutoScopes) {
    let mut state = State::default();
    state.grant_settings(scopes, chrono::Utc::now());
    CONSENT.with(|consent| {
        *consent.borrow_mut() = Some(Read {
            found: Found::Ok,
            state,
        })
    });
}

pub(super) fn schedule() -> AutoScopes {
    AutoScopes {
        schedule: true,
        ..AutoScopes::default()
    }
}

/// A window on this machine's daemon with a daily schedule in its config,
/// whose automatic removal hands its labels to the receiver.
pub(super) fn window_on<'a>(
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
        view.config.cleanup.auto_every_hours = 24;
        view.config.cleanup.auto_delay_secs = DELAY;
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

/// Starts the scheduled run over [`offered`] under `slot`.
fn start(
    view: &Entity<HerdrWindow>,
    slot: &'static Slot,
    cx: &mut VisualTestContext,
) -> Result<(), Refused> {
    update(view, cx, |view, window, cx| {
        view.start_auto_cleanup_with(Trigger::Schedule, slot, |_| Ok(offered()), window, cx)
    })
}

/// Starts the scheduled run and waits for its scan's listing.
fn start_and_scan(view: &Entity<HerdrWindow>, slot: &'static Slot, cx: &mut VisualTestContext) {
    start(view, slot, cx).unwrap();
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.listing().is_some())
        })
    });
    cx.run_until_parked();
}

/// The seconds left of the scheduled countdown, while one runs.
fn schedule_left(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<u64> {
    view.read_with(cx, |view, _| {
        match view.cleanup_drawer.as_ref()?.removal.as_ref()? {
            Removal::Pending(pending)
                if pending.requester == Requester::Auto(Trigger::Schedule) =>
            {
                Some(pending.starts_in)
            }
            _ => None,
        }
    })
}

/// The records of scheduled runs, taken.
fn records() -> Vec<(housekeeping::Outcome, housekeeping::JobResult)> {
    run::take_pending()
        .into_iter()
        .filter(|record| record.trigger == Trigger::Schedule)
        .map(|record| (record.outcome, record.result))
        .collect()
}

pub(super) fn toasts(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
) -> Vec<(String, String)> {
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
fn it_refuses_without_this_machine_s_verified_daemon(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _) = window_on(cx, &REMOVAL);
    arm(schedule());
    update(&view, cx, |view, _, _| view.live.local_daemon_peer = false);
    assert_eq!(start(&view, &SLOT, cx), Err(Refused::NoLocalPeer));
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_none()));
    assert!(run::active().is_none());
}

#[gpui::test]
fn it_runs_hidden_takes_no_focus_and_closes_no_other_drawer(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _) = window_on(cx, &REMOVAL);
    update(&view, cx, |view, window, cx| {
        view.open_claude_drawer(window, cx);
        window.focus(&view.focus, cx);
    });
    start(&view, &SLOT, cx).unwrap();
    view.read_with(cx, |view, _| {
        assert!(view.claude_drawer.is_some());
        assert!(view.cleanup_drawer.is_some());
        assert!(view.shown_cleanup_drawer().is_none());
    });
    assert!(cx.update(|window, cx| view.read(cx).focus.is_focused(window)));
    // It claims as the scheduled run from its scan on.
    assert_eq!(
        run::active().and_then(|run| run.trigger),
        Some(Trigger::Schedule)
    );
}

#[gpui::test]
fn it_never_replaces_a_drawer_that_shows_or_runs(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _) = window_on(cx, &REMOVAL);
    update(&view, cx, |view, _, _| {
        let scanned = offered();
        view.seed_cleanup_report(&scanned.report, &scanned.open);
    });
    assert_eq!(start(&view, &SLOT, cx), Err(Refused::DrawerOpen));
    // Hidden while it counts down: still its own run, and the phone is
    // told it counts down.
    update(&view, cx, |view, window, cx| {
        view.seed_cleanup_countdown(window, cx);
        view.leave_cleanup_drawer(Leave::MakeRoom, cx);
    });
    assert_eq!(start(&view, &SLOT, cx), Err(Refused::Countdown));
}

#[gpui::test]
fn it_replaces_a_hidden_idle_holder_keeping_its_summary(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _) = window_on(cx, &REMOVAL);
    update(&view, cx, |view, _, cx| {
        let scanned = offered();
        view.seed_cleanup_report(&scanned.report, &scanned.open);
        let drawer = view.cleanup_drawer.as_mut().unwrap();
        let report = crate::window::cleanup_drawer::report::RunReport::new(&Default::default());
        drawer.summary = Some(Summary::new(
            Default::default(),
            report,
            Vec::new(),
            Vec::new(),
        ));
        drawer.visible = false;
        cx.notify();
    });
    start(&view, &SLOT, cx).unwrap();
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert!(!drawer.visible);
        assert!(drawer.busy());
        assert!(drawer.summary.is_some());
    });
}

#[gpui::test]
fn an_armed_schedule_counts_down_announced_then_removes_only_the_safe_pick(
    cx: &mut TestAppContext,
) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm(schedule());
    start_and_scan(&view, &SLOT, cx);
    assert_eq!(schedule_left(&view, cx), Some(DELAY));
    // The first run too is announced before anything goes.
    let announced = toasts(&view, cx);
    assert!(
        announced
            .iter()
            .any(|(_, body)| body.contains(&DELAY.to_string())),
        "{announced:?}"
    );
    assert_eq!(
        run::active().and_then(|run| run.trigger),
        Some(Trigger::Schedule)
    );
    wait(cx, DELAY);
    let labels = received.recv_timeout(Duration::from_secs(10)).unwrap();
    // The cache with no pane in it goes; never the one under a pane (an
    // open checkout), the container, the volume or the prune.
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
        panic!("one finished scheduled run is recorded");
    };
    assert_eq!(removed, labels.len());
}

#[gpui::test]
fn a_schedule_not_armed_deletes_nothing(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    // After-scan on and armed, the schedule on but not armed: the one
    // does not stand in for the other.
    update(&view, cx, |view, _, _| {
        view.config.cleanup.auto_after_scan = true
    });
    arm(AutoScopes {
        after_scan: true,
        ..AutoScopes::default()
    });
    start_and_scan(&view, &SLOT, cx);
    assert_eq!(schedule_left(&view, cx), None);
    wait(cx, DELAY);
    assert!(received.try_recv().is_err());
    assert!(run::active().is_none());
}

#[gpui::test]
fn consent_withdrawn_during_the_countdown_stops_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm(schedule());
    start_and_scan(&view, &SLOT, cx);
    assert_eq!(schedule_left(&view, cx), Some(DELAY));
    CONSENT.with(|consent| *consent.borrow_mut() = None);
    wait(cx, DELAY);
    assert!(received.try_recv().is_err());
    assert_eq!(schedule_left(&view, cx), None);
    let [(housekeeping::Outcome::Cancelled, _)] = records()[..] else {
        panic!("the stopped run is recorded cancelled");
    };
}

#[gpui::test]
fn the_schedule_turned_off_during_the_countdown_stops_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm(schedule());
    start_and_scan(&view, &SLOT, cx);
    update(&view, cx, |view, _, cx| {
        view.config.cleanup.auto_every_hours = 0;
        view.auto_cleanup_config_changed(true, cx);
    });
    assert_eq!(schedule_left(&view, cx), None);
    wait(cx, DELAY);
    assert!(received.try_recv().is_err());
}

#[gpui::test]
fn closing_the_shown_drawer_during_the_countdown_cancels_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm(schedule());
    start_and_scan(&view, &SLOT, cx);
    update(&view, cx, |view, window, cx| {
        assert!(view.reshow_cleanup_drawer(window, cx));
        view.close_cleanup_drawer(cx);
    });
    assert_eq!(schedule_left(&view, cx), None);
    wait(cx, DELAY);
    assert!(received.try_recv().is_err());
}

#[gpui::test]
fn the_warning_reaches_the_desktop_even_with_notifications_off(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _) = window_on(cx, &REMOVAL);
    update(&view, cx, |view, _, _| {
        view.config.notifications.enabled = false;
        view.config.notifications.system = false;
    });
    crate::window::system_notifications::CLEANUP_POSTS.with(|posts| posts.borrow_mut().clear());
    arm(schedule());
    start_and_scan(&view, &SLOT, cx);
    assert_eq!(schedule_left(&view, cx), Some(DELAY));
    let posted = crate::window::system_notifications::CLEANUP_POSTS.with(|posts| posts.take());
    assert!(
        posted.iter().any(|body| body.contains(&DELAY.to_string())),
        "{posted:?}"
    );
}

#[gpui::test]
fn a_countdown_refused_after_the_scan_still_records_the_run_once(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _) = window_on(cx, &REMOVAL);
    // No removal to start with: the countdown is refused.
    AUTO_REMOVAL.with(|seam| *seam.borrow_mut() = None);
    arm(schedule());
    start_and_scan(&view, &SLOT, cx);
    assert_eq!(schedule_left(&view, cx), None);
    assert!(run::active().is_none());
    let [(housekeeping::Outcome::Cancelled, _)] = records()[..] else {
        panic!("the refused run is recorded cancelled, once");
    };
}

#[gpui::test]
fn a_checkout_open_in_another_local_window_is_kept(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    let other = cx.add_window(fixture_window);
    other
        .update(cx, |view, _, _| {
            crate::merged_cleanup::tests::merged_window(view);
            view.live.local_daemon_peer = true;
            let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
            let workspace_id = snapshot.workspaces[0].workspace_id.clone();
            snapshot
                .panes
                .push(herdr_client::protocol::ClientShellPane {
                    pane_id: "lib".into(),
                    tab_id: format!("{workspace_id}:lib"),
                    workspace_id,
                    label: None,
                    cwd: Some("/w/lib".into()),
                    foreground_cwd: None,
                    focused: false,
                    right_click_passthrough: false,
                });
            view.live.snapshot = Some(Arc::new(snapshot));
        })
        .unwrap();
    arm(schedule());
    start_and_scan(&view, &SLOT, cx);
    assert_eq!(schedule_left(&view, cx), Some(DELAY));
    wait(cx, DELAY);
    // The rest of the pick went; the cache under the other window's pane,
    // which goes when no other window has one there, stayed.
    let labels = received.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(!labels.is_empty());
    assert!(
        !labels.iter().any(|label| label.starts_with("/w/lib")),
        "{labels:?}"
    );
}

#[test]
fn only_a_scheduled_run_waits_the_configured_delay() {
    assert_eq!(Requester::Auto(Trigger::Schedule).delay(45), 45);
    let run_now = Requester::Auto(Trigger::PhoneRunNow {
        device_id: "phone".into(),
    });
    assert_eq!(run_now.delay(45), cleanup::PHONE_DELAY_SECS);
}
