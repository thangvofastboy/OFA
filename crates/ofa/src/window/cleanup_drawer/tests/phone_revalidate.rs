//! What a waiting clean up checks again when its countdown ends, shared by
//! the phone's and the automatic runs: a pane opened since in a picked
//! build artifact's project refuses the phone and is skipped by an
//! automatic run, while a pane in a folder above it does not count.
use super::*;
use crate::cleanup::{
    Outcome, PHONE_DELAY_SECS, PhoneRequest, Reason, RemoveProgress, ScanRef, Selection,
};
use removal::Wire;
use std::sync::mpsc;

fn update<T>(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut HerdrWindow, &mut Window, &mut Context<HerdrWindow>) -> T,
) -> T {
    cx.update(|window, cx| view.update(cx, |view, cx| f(view, window, cx)))
}

/// [`drawer_window`] on this machine's daemon, its drawer on [`offered`].
fn local<'a>(
    cx: &'a mut TestAppContext,
    slot: &'static Slot,
) -> (Entity<HerdrWindow>, &'a mut VisualTestContext) {
    let (view, cx) = drawer_window(cx);
    update(&view, cx, |view, _, _| {
        crate::merged_cleanup::tests::merged_window(view);
        view.live.local_daemon_peer = true;
        // An automatic countdown after a scan ends only while still on and
        // still confirmed.
        view.config.cleanup.auto_after_scan = true;
    });
    let mut state = crate::housekeeping::state::State::default();
    let scopes = crate::config::AutoScopes {
        after_scan: true,
        ..Default::default()
    };
    state.grant_settings(scopes, chrono::Utc::now());
    auto::CONSENT.with(|consent| {
        *consent.borrow_mut() = Some(crate::housekeeping::state::Read {
            found: crate::housekeeping::state::Found::Ok,
            state,
        });
    });
    open_offered(&view, slot, cx);
    (view, cx)
}

/// A pane in `cwd` opens in the window's session.
fn open_pane(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext, cwd: &str) {
    update(view, cx, |view, _, _| {
        let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
        let workspace_id = snapshot.workspaces[0].workspace_id.clone();
        snapshot
            .panes
            .push(herdr_client::protocol::ClientShellPane {
                pane_id: "opened".into(),
                tab_id: format!("{workspace_id}:opened"),
                workspace_id,
                label: None,
                cwd: Some(cwd.into()),
                foreground_cwd: None,
                focused: false,
                right_click_passthrough: false,
            });
        view.live.snapshot = Some(Arc::new(snapshot));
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

fn phone_request(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    labels: &[&str],
) -> PhoneRequest {
    update(view, cx, |view, window, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        let listing = drawer.listing().unwrap();
        PhoneRequest {
            device: "Pixel".into(),
            ids: labels.iter().map(|label| item_of(listing, label)).collect(),
            scan: ScanRef {
                id: drawer.scan_id.unwrap(),
                window: window.window_handle().window_id().as_u64(),
            },
        }
    })
}

fn latest_code(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<&'static str> {
    view.read_with(cx, |view, _| {
        view.cleanup_drawer
            .as_ref()
            .and_then(|drawer| drawer.phone.latest().map(|refused| refused.code))
    })
}

#[gpui::test]
fn a_pane_opened_in_a_picked_artifact_s_project_refuses_the_phone(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local(cx, &SLOT);
    let request = phone_request(&view, cx, &["/w/lib/target"]);
    let (given, received) = mpsc::channel();
    update(&view, cx, |view, window, cx| {
        view.phone_cleanup_remove_with(request, &REMOVAL, recording(given), Wire::LIVE, window, cx)
    })
    .unwrap();
    // Not in `target/` itself: anywhere in the project it is rebuilt from.
    open_pane(&view, cx, "/w/lib/src");
    wait(cx, PHONE_DELAY_SECS);
    assert!(received.try_recv().is_err(), "nothing was removed");
    assert_eq!(latest_code(&view, cx), Some("not_allowed"));
}

#[gpui::test]
fn a_pane_in_a_folder_above_the_project_does_not_count(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local(cx, &SLOT);
    let request = phone_request(&view, cx, &["/w/lib/target"]);
    let (given, received) = mpsc::channel();
    update(&view, cx, |view, window, cx| {
        view.phone_cleanup_remove_with(request, &REMOVAL, recording(given), Wire::LIVE, window, cx)
    })
    .unwrap();
    // A pane in the folder holding every project, as a home folder would:
    // it is in no project, so it blocks none of their artifacts.
    open_pane(&view, cx, "/w");
    wait(cx, PHONE_DELAY_SECS);
    let labels = received.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(labels, ["/w/lib/target"]);
    assert_eq!(latest_code(&view, cx), None);
}

#[gpui::test]
fn an_automatic_countdown_skips_what_was_opened_and_removes_the_rest(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local(cx, &SLOT);
    let request = phone_request(&view, cx, &["/w/app/target", "/w/lib/target"]);
    let (given, received) = mpsc::channel();
    update(&view, cx, |view, window, cx| {
        let requester = removal::Requester::Auto(crate::housekeeping::Trigger::AfterScan);
        view.start_cleanup_countdown(
            requester,
            request.scan,
            request.ids,
            &REMOVAL,
            recording(given),
            Wire::LIVE,
            window,
            cx,
        )
    })
    .unwrap();
    open_pane(&view, cx, "/w/lib/src");
    wait(cx, PHONE_DELAY_SECS);
    let labels = received.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(labels, ["/w/app/target"]);
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer.as_ref().unwrap().summary.is_some()
        })
    });
    let skipped = view.read_with(cx, |view, _| {
        view.cleanup_drawer
            .as_ref()
            .unwrap()
            .summary
            .as_ref()
            .unwrap()
            .skipped
            .clone()
    });
    let opened = Reason::Changed(cleanup::Changed::Opened);
    assert!(skipped.contains(&("/w/lib/target".to_owned(), reasons::text(&opened))));
    // An automatic run is never a phone's: nothing is refused to one.
    assert_eq!(latest_code(&view, cx), None);
}

#[gpui::test]
fn an_automatic_countdown_names_itself(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local(cx, &SLOT);
    let request = phone_request(&view, cx, &["/w/lib/target"]);
    let (given, _received) = mpsc::channel();
    update(&view, cx, |view, window, cx| {
        let requester = removal::Requester::Auto(crate::housekeeping::Trigger::Schedule);
        view.start_cleanup_countdown(
            requester,
            request.scan,
            request.ids,
            &REMOVAL,
            recording(given),
            Wire::LIVE,
            window,
            cx,
        )
    })
    .unwrap();
    let state = view.read_with(cx, |view, _| view.cleanup_drawer.as_ref().unwrap().state());
    let cleanup::State::Starting {
        ref device,
        requested_by: cleanup::StartedBy::Auto,
        ..
    } = state
    else {
        panic!("{state:?}");
    };
    // Untranslated, as a phone's name: the control protocol's `device`.
    assert_eq!(device, cleanup::THIS_COMPUTER);
    assert_eq!(
        view.read_with(cx, |view, _| view.control_cleanup_state()),
        state
    );
    // Cancelled like a phone's, at the computer.
    update(&view, cx, |view, _, cx| view.cancel_phone_cleanup(cx));
    assert!(view.read_with(cx, |view, _| {
        view.cleanup_drawer.as_ref().unwrap().removal.is_none()
    }));
}

/// The drawer on [`offered`] with an apt cache added, on this machine's
/// daemon, scanned under `slot`.
fn local_with_system<'a>(
    cx: &'a mut TestAppContext,
    slot: &'static Slot,
) -> (Entity<HerdrWindow>, &'a mut VisualTestContext) {
    let (view, cx) = drawer_window(cx);
    update(&view, cx, |view, _, _| {
        crate::merged_cleanup::tests::merged_window(view);
        view.live.local_daemon_peer = true;
    });
    let mut scanned = offered();
    scanned
        .report
        .system
        .found
        .push(cleanup::SystemEntry::AptCache(CacheSize::Exact(4 << 20)));
    update(&view, cx, |view, window, cx| {
        view.start_cleanup_scan(slot, move |_| Ok(scanned), window, cx);
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.listing().is_some())
        })
    });
    (view, cx)
}

/// The ids of the listing's items whose target `wanted` picks.
fn ids_where(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    wanted: impl Fn(&cleanup::Target) -> bool,
) -> Vec<usize> {
    view.read_with(cx, |view, _| {
        let listing = view.cleanup_drawer.as_ref().unwrap().listing().unwrap();
        listing
            .groups
            .iter()
            .flat_map(|group| &group.lines)
            .filter_map(|line| line.item)
            .filter(|id| listing.item(*id).is_some_and(|item| wanted(item.target())))
            .collect()
    })
}

fn auto_countdown(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    ids: Vec<usize>,
    slot: &'static Slot,
    given: mpsc::Sender<Vec<String>>,
) -> Result<u64, revalidate::Refusal> {
    let scan = phone_request(view, cx, &["/w/lib/target"]).scan;
    update(view, cx, |view, window, cx| {
        let requester = removal::Requester::Auto(crate::housekeeping::Trigger::AfterScan);
        view.start_cleanup_countdown(
            requester,
            scan,
            ids,
            slot,
            recording(given),
            Wire::LIVE,
            window,
            cx,
        )
    })
}

#[gpui::test]
fn an_automatic_run_given_an_administrator_s_item_never_counts_down(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local_with_system(cx, &SLOT);
    let mut ids = ids_where(&view, cx, |target| {
        matches!(target, cleanup::Target::System(_))
    });
    assert_eq!(ids.len(), 1, "the apt cache is listed");
    ids.extend(phone_request(&view, cx, &["/w/lib/target"]).ids);
    let (given, received) = mpsc::channel();
    let refused = auto_countdown(&view, cx, ids, &REMOVAL, given);
    assert!(
        matches!(
            refused,
            Err(revalidate::Refusal::Auto(cleanup::auto::Error::NeedsRoot))
        ),
        "{refused:?}"
    );
    wait(cx, PHONE_DELAY_SECS);
    assert!(received.try_recv().is_err(), "nothing was removed");
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert!(drawer.removal.is_none());
        assert!(drawer.claim.is_none());
    });
}

#[gpui::test]
fn an_automatic_run_keeps_only_what_it_may_remove(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local(cx, &SLOT);
    // Ids crafted past `auto::plan`: Docker's volume and container.
    let mut ids = ids_where(&view, cx, |target| {
        matches!(
            target,
            cleanup::Target::Volume { .. }
                | cleanup::Target::Container { .. }
                | cleanup::Target::Running { .. }
        )
    });
    assert_eq!(ids.len(), 2, "the volume and the container are listed");
    let labels: Vec<String> = view.read_with(cx, |view, _| {
        let listing = view.cleanup_drawer.as_ref().unwrap().listing().unwrap();
        ids.iter()
            .map(|id| rows::label(listing.item(*id).unwrap().target()))
            .collect()
    });
    ids.extend(phone_request(&view, cx, &["/w/lib/target"]).ids);
    let (given, received) = mpsc::channel();
    auto_countdown(&view, cx, ids, &REMOVAL, given).unwrap();
    wait(cx, PHONE_DELAY_SECS);
    let removed = received.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(removed, ["/w/lib/target"]);
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer.as_ref().unwrap().summary.is_some()
        })
    });
    let skipped = view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        drawer.summary.as_ref().unwrap().skipped.clone()
    });
    let never = reasons::text(&Reason::NotAuto);
    for label in labels {
        assert!(
            skipped.contains(&(label.clone(), never.clone())),
            "{label}: {skipped:?}"
        );
    }
}

#[gpui::test]
fn a_cancel_after_the_countdown_became_a_removal_changes_nothing(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local(cx, &SLOT);
    let request = phone_request(&view, cx, &["/w/lib/target"]);
    let (release, hold) = mpsc::channel::<()>();
    update(&view, cx, |view, window, cx| {
        view.phone_cleanup_remove_with(
            request,
            &REMOVAL,
            move |_, _| {
                let _ = hold.recv_timeout(Duration::from_secs(10));
                Outcome::default()
            },
            Wire::LIVE,
            window,
            cx,
        )
    })
    .unwrap();
    wait(cx, PHONE_DELAY_SECS);
    let running = |view: &HerdrWindow| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        matches!(drawer.removal, Some(Removal::Running { .. })) && drawer.claim.is_some()
    };
    assert!(view.read_with(cx, |view, _| running(view)), "it started");
    // The banner's Cancel, a moment too late.
    update(&view, cx, |view, _, cx| view.cancel_phone_cleanup(cx));
    assert!(
        view.read_with(cx, |view, _| running(view)),
        "the removal and its claim stay"
    );
    release.send(()).unwrap();
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer.as_ref().unwrap().summary.is_some()
        })
    });
}

#[gpui::test]
fn an_automatic_run_with_every_item_skipped_removes_nothing(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local(cx, &SLOT);
    let ids = phone_request(&view, cx, &["/w/lib/target"]).ids;
    let (given, received) = mpsc::channel();
    auto_countdown(&view, cx, ids, &REMOVAL, given).unwrap();
    open_pane(&view, cx, "/w/lib/src");
    wait(cx, PHONE_DELAY_SECS);
    assert!(received.try_recv().is_err(), "no removal ran");
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert!(drawer.removal.is_none(), "no removal started");
        assert!(drawer.claim.is_none(), "the claim went");
        let skipped = &drawer.summary.as_ref().unwrap().skipped;
        let opened = reasons::text(&Reason::Changed(cleanup::Changed::Opened));
        assert_eq!(skipped, &[("/w/lib/target".to_owned(), opened)]);
    });
}
