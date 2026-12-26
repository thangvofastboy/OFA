use super::*;
use crate::cleanup::{
    Outcome, PHONE_DELAY_SECS, PhoneRefusal, PhoneRequest, RemoveProgress, ScanRef, Selection,
    State,
};
use removal::{Removal, Requester, Wire};
use remove_flow::{start, state};
use std::sync::mpsc;

/// [`drawer_window`] on this machine's daemon, its drawer on [`offered`].
fn local_offered<'a>(
    cx: &'a mut TestAppContext,
    slot: &'static Slot,
) -> (Entity<HerdrWindow>, &'a mut VisualTestContext) {
    let (view, cx) = drawer_window(cx);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            crate::merged_cleanup::tests::merged_window(view);
            view.live.local_daemon_peer = true;
        })
    });
    open_offered(&view, slot, cx);
    (view, cx)
}

/// A request for the lines called `labels`, from the drawer's own scan.
fn request(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    labels: &[&str],
) -> PhoneRequest {
    let ids = state(view, cx, |drawer| {
        let listing = drawer.listing().unwrap();
        labels.iter().map(|label| item_of(listing, label)).collect()
    });
    request_ids(view, cx, ids)
}

/// A request for the items `ids`, from the drawer's own scan.
fn request_ids(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    ids: Vec<usize>,
) -> PhoneRequest {
    cx.update(|window, cx| {
        view.update(cx, |view, _| {
            let drawer = view.cleanup_drawer.as_ref().unwrap();
            PhoneRequest {
                // A direction override, which the drawer must not show.
                device: "Pixel\u{202e}".into(),
                ids,
                scan: ScanRef {
                    id: drawer.scan_id.unwrap(),
                    window: window.window_handle().window_id().as_u64(),
                },
            }
        })
    })
}

/// Sends `request`, whose removal hands `given` the labels it was asked
/// for and then holds until the drawer closes, so no scan of this machine
/// follows it.
fn send(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    request: PhoneRequest,
    slot: &'static Slot,
    given: mpsc::Sender<Vec<String>>,
) -> Result<u64, PhoneRefusal> {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.phone_cleanup_remove_with(
                request,
                slot,
                move |selection: Selection, job: &Job<'_, Option<RemoveProgress>>| {
                    let labels = selection
                        .items()
                        .iter()
                        .map(|item| rows::label(item.target()))
                        .collect();
                    let _ = given.send(labels);
                    let deadline = Instant::now() + Duration::from_secs(10);
                    while !job.cancelled() && Instant::now() < deadline {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Outcome::default()
                },
                Wire::LIVE,
                window,
                cx,
            )
        })
    })
}

/// Lets `seconds` of the countdown pass.
fn wait(cx: &mut VisualTestContext, seconds: u64) {
    for _ in 0..seconds {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
}

fn starts_in(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<u64> {
    view.read_with(cx, |view, _| view.phone_starts_in())
}

fn latest_code(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<&'static str> {
    state(view, cx, |drawer| {
        drawer.phone.latest().map(|refused| refused.code)
    })
}

#[gpui::test]
fn a_phone_pick_waits_then_runs_exactly_what_it_named(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local_offered(cx, &SLOT);
    let (given, received) = mpsc::channel();
    let picked = request(&view, cx, &["Build cache", "/w/lib/target"]);
    assert!(matches!(
        send(&view, cx, picked, &REMOVAL, given),
        Ok(PHONE_DELAY_SECS)
    ));
    assert_eq!(starts_in(&view, cx), Some(PHONE_DELAY_SECS));
    let starting = view.read_with(cx, |view, _| view.control_cleanup_state());
    assert_eq!(
        starting,
        State::Starting {
            device: "Pixel".into(),
            requested_by: cleanup::StartedBy::Phone,
            starts_in: PHONE_DELAY_SECS,
        }
    );
    draw(cx);
    assert!(cx.debug_bounds("cleanup-phone-starting").is_some());
    // Locked while it waits: the computer's ticks cannot change it.
    assert!(state(&view, cx, |drawer| drawer.removal.is_some()));

    wait(cx, PHONE_DELAY_SECS - 1);
    assert_eq!(starts_in(&view, cx), Some(1));
    assert!(
        received.try_recv().is_err(),
        "nothing runs before the delay"
    );

    wait(cx, 1);
    let labels = received.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(labels, ["/w/lib/target", "Build cache"]);
    assert!(
        state(&view, cx, |drawer| {
            drawer
                .phone
                .audit
                .as_ref()
                .map(|audit| audit.device.clone())
        })
        .is_some_and(|device| device == "Pixel")
    );
    // Close before the run ends, so no scan of this machine follows.
    cx.update(|_, cx| view.update(cx, |view, cx| view.close_cleanup_drawer(cx)));
}

#[gpui::test]
fn cancel_at_the_computer_or_closing_the_drawer_runs_nothing(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local_offered(cx, &SLOT);
    let (given, received) = mpsc::channel();
    let picked = request(&view, cx, &["/w/lib/target"]);
    send(&view, cx, picked.clone(), &REMOVAL, given.clone()).unwrap();
    draw(cx);
    click_on(cx, "cleanup-phone-cancel");
    assert_eq!(starts_in(&view, cx), None);
    wait(cx, PHONE_DELAY_SECS + 1);
    assert!(received.try_recv().is_err());
    assert!(state(&view, cx, |drawer| drawer.removal.is_none()));

    // The same pick may be sent again, and closing the drawer drops it.
    send(&view, cx, picked, &REMOVAL, given).unwrap();
    cx.update(|_, cx| view.update(cx, |view, cx| view.close_cleanup_drawer(cx)));
    wait(cx, PHONE_DELAY_SECS + 1);
    assert!(received.try_recv().is_err());
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_none()));
}

#[gpui::test]
fn the_phone_cancels_only_the_clean_up_its_scan_started(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local_offered(cx, &SLOT);
    let (given, received) = mpsc::channel();
    let picked = request(&view, cx, &["/w/lib/target"]);
    let scan = picked.scan;
    send(&view, cx, picked, &REMOVAL, given).unwrap();
    let cancel = |cx: &mut VisualTestContext, scan: ScanRef| {
        cx.update(|_, cx| view.update(cx, |view, cx| view.phone_cleanup_cancel(scan, cx)))
    };
    let other = ScanRef {
        id: scan.id + 1,
        ..scan
    };
    assert!(matches!(
        cancel(cx, other),
        Err(PhoneRefusal::NothingPending)
    ));
    assert!(starts_in(&view, cx).is_some());
    assert!(cancel(cx, scan).is_ok());
    assert_eq!(starts_in(&view, cx), None);
    assert!(matches!(
        cancel(cx, scan),
        Err(PhoneRefusal::NothingPending)
    ));
    wait(cx, PHONE_DELAY_SECS + 1);
    assert!(received.try_recv().is_err());
}

#[gpui::test]
fn a_stale_scan_or_another_window_is_refused(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local_offered(cx, &SLOT);
    let (given, received) = mpsc::channel();
    let picked = request(&view, cx, &["/w/lib/target"]);
    let stale = PhoneRequest {
        scan: ScanRef {
            id: picked.scan.id + 1,
            ..picked.scan
        },
        ..picked.clone()
    };
    let elsewhere = PhoneRequest {
        scan: ScanRef {
            window: picked.scan.window + 1,
            ..picked.scan
        },
        ..picked.clone()
    };
    for refused in [stale, elsewhere] {
        assert!(matches!(
            send(&view, cx, refused, &REMOVAL, given.clone()),
            Err(PhoneRefusal::Changed)
        ));
    }
    assert_eq!(latest_code(&view, cx), Some("changed"));
    draw(cx);
    assert!(cx.debug_bounds("cleanup-phone-refused").is_some());
    // A scan that finished in another window makes this list stale too.
    phone::next_scan_id();
    assert!(matches!(
        send(&view, cx, picked, &REMOVAL, given),
        Err(PhoneRefusal::Changed)
    ));
    assert!(state(&view, cx, |drawer| drawer.removal.is_none()));
    wait(cx, PHONE_DELAY_SECS + 1);
    assert!(received.try_recv().is_err());
}

#[gpui::test]
fn a_worktree_its_merged_pull_request_no_longer_offers_is_refused(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local_offered(cx, &SLOT);
    let (given, _received) = mpsc::channel();
    let mut picked = request(&view, cx, &["/w/lib/target"]);
    let tree = state(&view, cx, |drawer| {
        let listing = drawer.listing().unwrap();
        (0..)
            .map_while(|id| listing.item(id).map(|item| (id, item)))
            .find(|(_, item)| matches!(item.target(), cleanup::Target::Workspace(_)))
            .map(|(id, _)| id)
            .unwrap()
    });
    picked.ids.push(tree);
    // This fixture's daemon has no merged workspace of that number.
    assert!(matches!(
        send(&view, cx, picked, &REMOVAL, given),
        Err(PhoneRefusal::Workspace(_))
    ));
    assert_eq!(latest_code(&view, cx), Some("not_allowed"));
}

#[gpui::test]
fn busy_while_confirming_waiting_or_running(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local_offered(cx, &SLOT);
    let (given, received) = mpsc::channel();
    let picked = request(&view, cx, &["/w/lib/target"]);
    let set_confirming = |cx: &mut VisualTestContext, on: bool| {
        cx.update(|_, cx| {
            view.update(cx, |view, _| {
                view.cleanup_drawer.as_mut().unwrap().confirming = on;
            })
        })
    };
    // The person at the computer is deciding.
    set_confirming(cx, true);
    assert!(matches!(
        send(&view, cx, picked.clone(), &REMOVAL, given.clone()),
        Err(PhoneRefusal::Busy)
    ));
    set_confirming(cx, false);

    send(&view, cx, picked.clone(), &REMOVAL, given.clone()).unwrap();
    // A second phone request while one waits.
    assert!(matches!(
        send(&view, cx, picked, &REMOVAL, given.clone()),
        Err(PhoneRefusal::Busy)
    ));
    // The desktop's Delete while one waits opens no confirmation.
    cx.update(|_, cx| view.update(cx, |view, cx| view.ask_cleanup_removal(cx)));
    assert!(state(&view, cx, |drawer| !drawer.confirming));
    // A rescan while one waits is refused and says so.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.scan_cleanup(ScanOrigin::User, window, cx)
        })
    });
    assert!(state(&view, cx, |drawer| {
        drawer.starting()
            && matches!(
                drawer.notice.as_ref().map(|notice| &notice.failure),
                Some(Failure::RemovalBusy)
            )
    }));

    // The phone's own clean up still runs once the delay is over.
    wait(cx, PHONE_DELAY_SECS);
    received.recv_timeout(Duration::from_secs(10)).unwrap();
    cx.update(|_, cx| view.update(cx, |view, cx| view.close_cleanup_drawer(cx)));
}

#[gpui::test]
fn busy_while_worktrees_wait_on_herdr(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local_offered(cx, &SLOT);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.cleanup_drawer.as_mut().unwrap().removal =
                Some(Removal::Worktrees(removal::Stage::waiting()));
        })
    });
    let (given, received) = mpsc::channel();
    let picked = request(&view, cx, &["/w/lib/target"]);
    assert!(matches!(
        send(&view, cx, picked, &REMOVAL, given),
        Err(PhoneRefusal::Busy)
    ));
    assert_eq!(latest_code(&view, cx), Some("busy"));
    assert!(state(&view, cx, |drawer| {
        matches!(drawer.removal, Some(Removal::Worktrees(_)))
    }));
    assert!(received.try_recv().is_err());
}

#[gpui::test]
fn a_pane_opened_in_the_worktree_during_the_delay_stops_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    let tree = cx.update(|_, cx| {
        view.update(cx, |view, _| {
            crate::merged_cleanup::tests::merged_window(view);
            view.live.local_daemon_peer = true;
            let workspace = &view.live.snapshot.as_ref().unwrap().workspaces[4];
            fixtures::Worktree {
                number: Some(8),
                workspace: workspace.workspace_id.clone(),
                ..removable(&workspace.label, "/w/merged")
            }
        })
    });
    let mut scanned = offered();
    scanned.open.clear();
    scanned.report.worktrees.workspaces = vec![tree];
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_scan(&SLOT, move |_| Ok(scanned), window, cx);
        })
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.listing().is_some())
        })
    });
    let id = state(&view, cx, |drawer| {
        let listing = drawer.listing().unwrap();
        (0..)
            .map_while(|id| listing.item(id).map(|item| (id, item)))
            .find(|(_, item)| matches!(item.target(), cleanup::Target::Workspace(_)))
            .map(|(id, _)| id)
            .unwrap()
    });
    let (given, received) = mpsc::channel();
    let picked = request_ids(&view, cx, vec![id]);
    // A merged worktree no pane is in may be removed from the phone.
    send(&view, cx, picked, &REMOVAL, given).unwrap();
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
            let workspace_id = snapshot.workspaces[4].workspace_id.clone();
            snapshot
                .panes
                .push(herdr_client::protocol::ClientShellPane {
                    pane_id: "opened".into(),
                    tab_id: format!("{workspace_id}:opened"),
                    workspace_id,
                    label: None,
                    cwd: Some("/w/merged/src".into()),
                    foreground_cwd: None,
                    focused: false,
                    right_click_passthrough: false,
                });
            view.live.snapshot = Some(Arc::new(snapshot));
        })
    });
    wait(cx, PHONE_DELAY_SECS);
    assert!(received.try_recv().is_err());
    assert!(state(&view, cx, |drawer| drawer.removal.is_none()));
    assert_eq!(latest_code(&view, cx), Some("not_allowed"));
}

#[test]
fn the_computer_s_notice_reaches_the_os_notification_center() {
    let notice = phone::phone_notice("Pixel", Instant::now());
    // Client-local feedback never leaves the window.
    assert!(!notice.is_local_feedback());
    assert_eq!(notice.title, "Clean up from Pixel");
    assert_eq!(
        notice.kind,
        herdr_client::protocol::SemanticNotificationKind::Custom
    );
    assert!(notice.workspace_id.is_none() && notice.pane_id.is_none());
}

#[gpui::test]
fn start_cleanup_from_refuses_while_a_run_is_on(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local_offered(cx, &SLOT);
    let (release, hold) = mpsc::channel::<()>();
    start(
        &view,
        &REMOVAL,
        move |_, _| {
            let _ = hold.recv();
            Outcome::default()
        },
        cx,
    );
    let (given, received) = mpsc::channel();
    let picked = request(&view, cx, &["/w/lib/target"]);
    assert!(matches!(
        send(&view, cx, picked, &REMOVAL, given),
        Err(PhoneRefusal::Busy)
    ));
    let refused = cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_from(
                Vec::new(),
                Requester::Desktop,
                &REMOVAL,
                |_, _| Outcome::default(),
                Wire::LIVE,
                window,
                cx,
            )
        })
    });
    assert!(matches!(refused, Err(PhoneRefusal::Busy)));
    assert!(state(&view, cx, |drawer| {
        matches!(drawer.removal, Some(Removal::Running { .. }))
    }));
    assert!(received.try_recv().is_err());
    cx.update(|_, cx| view.update(cx, |view, cx| view.close_cleanup_drawer(cx)));
    let _ = release.send(());
}

#[gpui::test]
fn guards_failing_at_the_deadline_end_in_a_refusal(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local_offered(cx, &SLOT);
    let (given, received) = mpsc::channel();
    let picked = request(&view, cx, &["/w/lib/target"]);
    send(&view, cx, picked, &REMOVAL, given).unwrap();
    // A scan finished in another window meanwhile.
    phone::next_scan_id();
    wait(cx, PHONE_DELAY_SECS);
    assert!(received.try_recv().is_err());
    assert!(state(&view, cx, |drawer| drawer.removal.is_none()));
    assert_eq!(latest_code(&view, cx), Some("changed"));
}

#[gpui::test]
fn leaving_this_machine_s_session_during_the_delay_ends_in_a_refusal(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local_offered(cx, &SLOT);
    let (given, received) = mpsc::channel();
    let picked = request(&view, cx, &["/w/lib/target"]);
    send(&view, cx, picked, &REMOVAL, given).unwrap();
    cx.update(|_, cx| view.update(cx, |view, _| view.live.local_daemon_peer = false));
    wait(cx, PHONE_DELAY_SECS);
    assert!(received.try_recv().is_err());
    assert!(state(&view, cx, |drawer| drawer.removal.is_none()));
    assert_eq!(latest_code(&view, cx), Some("not_local"));
}

#[gpui::test]
fn the_drawer_keeps_only_the_latest_refusals(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = local_offered(cx, &SLOT);
    let (given, _received) = mpsc::channel();
    let mut picked = request(&view, cx, &["/w/lib/target"]);
    picked.scan.id += 1;
    for _ in 0..25 {
        let _ = send(&view, cx, picked.clone(), &REMOVAL, given.clone());
    }
    assert_eq!(state(&view, cx, |drawer| drawer.phone.refused_count()), 20);
}

#[gpui::test]
fn the_phone_view_names_the_scan_and_only_its_lines(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = local_offered(cx, &SLOT);
    let picked = request(&view, cx, &["/w/lib/target"]);
    let seen = cx.update(|window, cx| view.read(cx).phone_cleanup_view(window));
    assert_eq!(seen.scan, Some(picked.scan));
    assert!(matches!(seen.state, State::Report { .. }));
    assert!(
        seen.lines
            .iter()
            .any(|line| line.id == picked.ids[0] && line.phone)
    );
    assert!(seen.report.is_none() && seen.refused.is_none());
    let wire = serde_json::to_value(&seen).unwrap();
    assert_eq!(wire["scan"]["window"], picked.scan.window.to_string());
}
