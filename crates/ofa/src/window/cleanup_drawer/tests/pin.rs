//! A run is pinned to the device its scan ran on: a host switch hides it
//! and it goes on there, a restarted daemon stops it, and worktrees, which
//! only the shown device's pull request lookups cover, are skipped while
//! the window shows another device.
use super::*;
use crate::{
    cleanup::{
        Changed, Outcome, PHONE_DELAY_SECS, PhoneRefusal, PhoneRequest, Probed, Reason,
        RemoveProgress, Requested, ScanRef, Selection,
    },
    state::ConnectionStatus,
};
use removal::{Removal, Requester, Wire};
use std::sync::{Arc, Mutex, atomic::AtomicBool, mpsc};

fn update<T>(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut HerdrWindow, &mut Window, &mut Context<HerdrWindow>) -> T,
) -> T {
    cx.update(|window, cx| view.update(cx, |view, cx| f(view, window, cx)))
}

/// The drawer on [`offered`], scanned on this machine's daemon, whose
/// endpoint keeps its own copy of the snapshot as the poll loop does.
fn pinned<'a>(
    cx: &'a mut TestAppContext,
    slot: &'static Slot,
) -> (Entity<HerdrWindow>, &'a mut VisualTestContext) {
    let (view, cx) = drawer_window(cx);
    update(&view, cx, |view, _, _| {
        crate::merged_cleanup::tests::merged_window(view);
        view.live.local_daemon_peer = true;
        view.endpoints[0].live = view.live.clone();
        // Leaving a connected endpoint needs one that can hand its surface over.
        view.endpoints[0].live.supports_surface = true;
    });
    open_offered(&view, slot, cx);
    (view, cx)
}

/// Switches the window to an SSH device.
fn switch_host(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    update(view, cx, |view, _, cx| {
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
}

fn wait(cx: &mut VisualTestContext, seconds: u64) {
    for _ in 0..seconds {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
}

/// A removal that hands `given` the labels it was asked for and ends.
fn recording(
    given: mpsc::Sender<Vec<String>>,
) -> impl FnOnce(Selection, &Job<'_, Option<RemoveProgress>>) -> Outcome + Send + 'static {
    move |selection, _| {
        let labels = selection
            .items()
            .iter()
            .map(|item| rows::label(item.target()))
            .collect();
        let _ = given.send(labels);
        Outcome::default()
    }
}

/// A phone's countdown for the lines called `labels`.
fn phone_countdown(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    labels: &[&str],
    slot: &'static Slot,
    given: mpsc::Sender<Vec<String>>,
) {
    update(view, cx, |view, window, cx| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        let listing = drawer.listing().unwrap();
        let request = PhoneRequest {
            device: "Pixel".into(),
            ids: labels.iter().map(|label| item_of(listing, label)).collect(),
            scan: ScanRef {
                id: drawer.scan_id.unwrap(),
                window: window.window_handle().window_id().as_u64(),
            },
        };
        view.phone_cleanup_remove_with(request, slot, recording(given), Wire::LIVE, window, cx)
            .unwrap();
    });
}

fn latest_code(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<&'static str> {
    view.read_with(cx, |view, _| {
        view.cleanup_drawer
            .as_ref()
            .and_then(|drawer| drawer.phone.latest().map(|refused| refused.code))
    })
}

fn skipped(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Vec<(String, String)> {
    view.read_with(cx, |view, _| {
        view.cleanup_drawer
            .as_ref()
            .unwrap()
            .summary
            .as_ref()
            .unwrap()
            .skipped
            .clone()
    })
}

#[gpui::test]
fn a_host_switch_during_a_countdown_runs_it_on_the_pinned_device(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = pinned(cx, &SLOT);
    let (given, received) = mpsc::channel();
    phone_countdown(&view, cx, &["/w/lib/target"], &REMOVAL, given);
    switch_host(&view, cx);
    assert!(view.read_with(cx, |view, _| view.shown_cleanup_drawer().is_none()));
    wait(cx, PHONE_DELAY_SECS);
    let labels = received.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(labels, ["/w/lib/target"]);
    assert_eq!(latest_code(&view, cx), None);
}

#[gpui::test]
fn a_restarted_daemon_during_a_countdown_refuses_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = pinned(cx, &SLOT);
    let (given, received) = mpsc::channel();
    phone_countdown(&view, cx, &["/w/lib/target"], &REMOVAL, given);
    update(&view, cx, |view, _, _| {
        let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
        snapshot.boot_id = "another-boot".into();
        view.live.snapshot = Some(Arc::new(snapshot));
    });
    wait(cx, PHONE_DELAY_SECS);
    assert!(received.try_recv().is_err(), "nothing ran on another boot");
    assert_eq!(latest_code(&view, cx), Some("changed"));
}

#[gpui::test]
fn worktrees_are_held_back_while_another_device_is_shown(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = pinned(cx, &SLOT);
    // Hidden and idle, the drawer is kept across the switch, as one whose
    // scan finished while hidden is.
    update(&view, cx, |view, _, _| {
        view.cleanup_drawer.as_mut().unwrap().visible = false;
    });
    switch_host(&view, cx);
    let (given, received) = mpsc::channel();
    let items: Vec<_> = view.read_with(cx, |view, _| {
        let listing = view.cleanup_drawer.as_ref().unwrap().listing().unwrap();
        ["/w/lib/target", "done"]
            .iter()
            .map(|label| listing.item(item_of(listing, label)).unwrap().clone())
            .collect()
    });
    let started = update(&view, cx, |view, window, cx| {
        view.start_cleanup_from(
            items,
            Requester::Desktop,
            &REMOVAL,
            recording(given),
            Wire::LIVE,
            window,
            cx,
        )
    });
    assert!(started.is_ok(), "{started:?}");
    let labels = received.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(labels, ["/w/lib/target"]);
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer.as_ref().unwrap().summary.is_some()
        })
    });
    assert!(skipped(&view, cx).contains(&("done".to_owned(), reasons::text(&Reason::OtherDevice))));
}

#[gpui::test]
fn a_host_switch_during_a_removal_skips_its_worktrees(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    static SENT: Mutex<usize> = Mutex::new(0);
    fn never_sent(_: &mut HerdrWindow, _: Probed) -> Result<Requested, Box<cleanup::Refused>> {
        *SENT.lock().unwrap() += 1;
        panic!("a worktree was sent while another device is shown");
    }
    fn probed(job: cleanup::WorkspaceJob, _: &AtomicBool) -> Probed {
        Probed {
            job,
            report: Ok(crate::merged_cleanup::Report::default()),
            same_checkout: true,
        }
    }
    let (view, cx) = pinned(cx, &SLOT);
    let job = update(&view, cx, |view, _, _| worktrees::job(view));
    let label = rows::label(job.item().target());
    let (release, hold) = mpsc::channel::<()>();
    update(&view, cx, |view, window, cx| {
        let run = move |_, _: &Job<'_, _>| {
            let _ = hold.recv_timeout(Duration::from_secs(10));
            Outcome {
                workspaces: vec![job],
                ..Outcome::default()
            }
        };
        let wire = Wire {
            probe: probed,
            send: never_sent,
        };
        view.start_cleanup_removal(&REMOVAL, Selection::default(), run, wire, window, cx);
    });
    switch_host(&view, cx);
    release.send(()).unwrap();
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer.as_ref().unwrap().summary.is_some()
        })
    });
    assert_eq!(*SENT.lock().unwrap(), 0);
    assert!(skipped(&view, cx).contains(&(label, reasons::text(&Reason::OtherDevice))));
    assert!(view.read_with(cx, |view, _| {
        !matches!(
            view.cleanup_drawer.as_ref().unwrap().removal,
            Some(Removal::Worktrees(_))
        )
    }));
}

#[gpui::test]
fn a_switch_while_a_worktree_is_probed_sends_nothing(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    fn sent(_: &mut HerdrWindow, probed: Probed) -> Result<Requested, Box<cleanup::Refused>> {
        Ok(probed.job.requested((0, 0), "req-1".into()))
    }
    fn probed(view: &mut HerdrWindow) -> Probed {
        Probed {
            job: worktrees::job(view),
            report: Ok(crate::merged_cleanup::Report::default()),
            same_checkout: true,
        }
    }
    let (view, cx) = pinned(cx, &SLOT);
    let (first, second) = update(&view, cx, |view, _, _| (probed(view), probed(view)));
    let shown = update(&view, cx, |view, _, _| view.send_worktree(first, sent));
    assert!(shown.is_ok());
    // The probe ran with this machine shown; the send finds another device.
    // A drawer with worktrees in flight is busy, so the switch hides it.
    update(&view, cx, |view, _, _| {
        view.cleanup_drawer.as_mut().unwrap().visible = false;
    });
    switch_host(&view, cx);
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_some()));
    let refused = update(&view, cx, |view, _, _| {
        view.send_worktree(second, |_, _| panic!("sent to another device"))
    });
    assert!(matches!(
        refused.err().map(|refused| refused.reason),
        Some(Reason::OtherDevice)
    ));
}

#[gpui::test]
fn a_shown_device_that_restarted_or_dropped_skips_worktrees_for_that(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    fn probed(view: &mut HerdrWindow) -> Probed {
        Probed {
            job: worktrees::job(view),
            report: Ok(crate::merged_cleanup::Report::default()),
            same_checkout: true,
        }
    }
    fn never(_: &mut HerdrWindow, _: Probed) -> Result<Requested, Box<cleanup::Refused>> {
        panic!("a worktree was sent to a changed device")
    }
    let (view, cx) = pinned(cx, &SLOT);
    let (first, second) = update(&view, cx, |view, _, _| (probed(view), probed(view)));
    let restarted = update(&view, cx, |view, _, _| {
        let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
        snapshot.boot_id = "another-boot".into();
        view.live.snapshot = Some(Arc::new(snapshot));
        view.send_worktree(first, never)
    });
    assert!(matches!(
        restarted.err().map(|refused| refused.reason),
        Some(Reason::Changed(Changed::Boot))
    ));
    let dropped = update(&view, cx, |view, _, _| {
        view.live.status = ConnectionStatus::Disconnected;
        view.send_worktree(second, never)
    });
    assert!(matches!(
        dropped.err().map(|refused| refused.reason),
        Some(Reason::Disconnected)
    ));
}

#[gpui::test]
fn a_removal_settling_hidden_leaves_no_list_for_a_phone(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    static PHONE: Slot = Slot::new();
    let (view, cx) = pinned(cx, &SLOT);
    let (old, line) = view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        let listing = drawer.listing().unwrap();
        (drawer.scan_id.unwrap(), item_of(listing, "/w/lib/target"))
    });
    update(&view, cx, |view, window, cx| {
        let run = |_, _: &Job<'_, Option<RemoveProgress>>| Outcome::default();
        view.start_cleanup_removal(&REMOVAL, Selection::default(), run, Wire::LIVE, window, cx);
        view.close_cleanup_drawer(cx);
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer.as_ref().unwrap().summary.is_some()
        })
    });
    // The phone still holds the list from before the removal.
    let (given, received) = mpsc::channel();
    let refused = update(&view, cx, |view, window, cx| {
        let request = PhoneRequest {
            device: "Pixel".into(),
            ids: vec![line],
            scan: ScanRef {
                id: old,
                window: window.window_handle().window_id().as_u64(),
            },
        };
        view.phone_cleanup_remove_with(request, &PHONE, recording(given), Wire::LIVE, window, cx)
    });
    assert!(matches!(refused, Err(PhoneRefusal::Changed)));
    wait(cx, PHONE_DELAY_SECS);
    assert!(
        received.try_recv().is_err(),
        "nothing ran from the old list"
    );
}
