use super::*;
use crate::cleanup::{Phase, Step};
use std::sync::mpsc;

fn step(done: usize) -> Step {
    Step {
        done,
        phase: Phase::Caches,
        total: 5,
    }
}

fn scanned() -> Scanned {
    let mut report = report(local_docker(DockerItems::default()));
    report
        .worktrees
        .workspaces
        .push(removable("done", "/w/done"));
    report
        .caches
        .found
        .push(cache("/w/app", "target", CacheSize::Exact(4096)));
    Scanned {
        open: vec![PathBuf::from("/w/app/src")],
        polkit_installed: false,
        report,
    }
}

fn click(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.right_bar_click(Item::Cleanup, window, cx);
        })
    });
}

fn running_step(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<Step> {
    view.read_with(cx, |view, _| match &view.cleanup_drawer.as_ref()?.scan {
        Scan::Running { progress, .. } => *progress.lock().unwrap(),
        _ => None,
    })
}

fn is_done(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| {
        matches!(
            view.cleanup_drawer.as_ref().map(|d| &d.scan),
            Some(Scan::Done(_))
        )
    })
}

#[gpui::test]
fn the_strip_item_opens_the_drawer_and_a_second_click_closes_it(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    draw(cx);
    assert!(cx.debug_bounds(Item::Cleanup.id()).is_some());

    // The fixture is not the local daemon's session: no scan starts, and the
    // drawer says so instead of scanning another machine's paths.
    click(&view, cx);
    draw(cx);
    assert!(cx.debug_bounds("cleanup-drawer").is_some());
    assert!(cx.debug_bounds("cleanup-failure").is_some());
    assert!(cx.debug_bounds("cleanup-progress").is_none());

    click(&view, cx);
    draw(cx);
    assert!(cx.debug_bounds("cleanup-drawer").is_none());
}

#[gpui::test]
fn the_scan_shows_its_progress_then_its_groups(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    let (advance, wait) = mpsc::channel::<()>();
    let (finish, end) = mpsc::channel::<()>();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_scan(
                &SLOT,
                move |job| {
                    let write = |done| *job.progress().lock().unwrap() = Some(step(done));
                    write(1);
                    let _ = wait.recv();
                    write(3);
                    let _ = end.recv();
                    Ok(scanned())
                },
                window,
                cx,
            );
        })
    });

    tick_until(cx, |cx| running_step(&view, cx) == Some(step(1)));
    draw(cx);
    for selector in [
        "cleanup-drawer",
        "cleanup-spinner",
        "cleanup-progress",
        "cleanup-progress-fill",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
    assert!(cx.debug_bounds("cleanup-group-caches").is_none());
    let (first, _) = rows::scanning(Some(step(1)));

    advance.send(()).unwrap();
    tick_until(cx, |cx| running_step(&view, cx) == Some(step(3)));
    let (second, _) = rows::scanning(Some(step(3)));
    assert_ne!(first, second, "the text follows the step");
    assert_eq!(second, "Scanning\u{2026} build caches (4/5)");

    finish.send(()).unwrap();
    tick_until(cx, |cx| is_done(&view, cx));
    draw(cx);
    for kind in [
        rows::Kind::Worktrees,
        rows::Kind::Caches,
        rows::Kind::Docker,
    ] {
        assert!(cx.debug_bounds(kind.id()).is_some(), "{kind:?}");
        assert!(cx.debug_bounds(kind.header_id()).is_some());
    }
    assert!(cx.debug_bounds("cleanup-total").is_none());
    assert!(cx.debug_bounds("cleanup-group-caches-total").is_some());
    assert!(cx.debug_bounds("cleanup-open-mark").is_some());
    assert!(cx.debug_bounds("cleanup-progress").is_none());
    assert!(!SLOT.is_taken());

    // A group folds away and back.
    let Some(header) = cx.debug_bounds("cleanup-group-caches-header") else {
        panic!("no header");
    };
    cx.simulate_click(header.center(), Modifiers::default());
    cx.update(|_, cx| {
        let drawer = view.read(cx).cleanup_drawer.as_ref().unwrap();
        assert!(drawer.collapsed.contains(&rows::Kind::Caches));
    });
}

#[gpui::test]
fn closing_the_drawer_hides_the_scan_and_stop_cancels_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    let (started, running) = mpsc::channel::<()>();
    let (seen, observed) = mpsc::channel::<bool>();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_scan(
                &SLOT,
                move |job| {
                    let _ = started.send(());
                    let deadline = Instant::now() + Duration::from_secs(10);
                    while !job.cancel_flag().load(Ordering::Acquire) && Instant::now() < deadline {
                        std::thread::yield_now();
                    }
                    let _ = seen.send(job.cancel_flag().load(Ordering::Acquire));
                    Err(cleanup::Error::Cancelled)
                },
                window,
                cx,
            );
        })
    });
    running.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(observed.try_recv().is_err(), "not cancelled while open");

    cx.update(|_, cx| view.update(cx, |view, cx| view.close_cleanup_drawer(cx)));
    draw(cx);
    assert!(cx.debug_bounds("cleanup-drawer").is_none());
    assert!(observed.try_recv().is_err(), "hiding cancelled the scan");
    cx.update(|_, cx| view.update(cx, |view, cx| view.stop_cleanup(cx)));
    assert!(observed.recv_timeout(Duration::from_secs(10)).unwrap());
    let deadline = Instant::now() + Duration::from_secs(10);
    while SLOT.is_taken() {
        assert!(Instant::now() < deadline, "the slot was not freed");
        std::thread::yield_now();
    }
}

#[gpui::test]
fn clicking_outside_keeps_the_drawer_open_and_close_hides_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    let (seen, observed) = mpsc::channel::<bool>();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_scan(
                &SLOT,
                move |job| {
                    let deadline = Instant::now() + Duration::from_secs(10);
                    while !job.cancel_flag().load(Ordering::Acquire) && Instant::now() < deadline {
                        std::thread::yield_now();
                    }
                    let _ = seen.send(job.cancel_flag().load(Ordering::Acquire));
                    Err(cleanup::Error::Cancelled)
                },
                window,
                cx,
            );
        })
    });
    std::thread::sleep(SLIDE + Duration::from_millis(60));
    draw(cx);
    let Some(scrim) = cx.debug_bounds("cleanup-drawer-scrim") else {
        panic!("no scrim");
    };
    cx.simulate_click(scrim.origin + point(px(4.), px(4.)), Modifiers::default());
    cx.update(|_, cx| assert!(view.read(cx).cleanup_drawer.is_some()));

    let Some(close) = cx.debug_bounds("cleanup-drawer-close") else {
        panic!("no close");
    };
    cx.simulate_click(close.center(), Modifiers::default());
    cx.update(|_, cx| assert!(view.read(cx).shown_cleanup_drawer().is_none()));
    assert!(observed.try_recv().is_err(), "hiding cancelled the scan");
    cx.update(|_, cx| view.update(cx, |view, cx| view.stop_cleanup(cx)));
    assert!(observed.recv_timeout(Duration::from_secs(10)).unwrap());
}

#[gpui::test]
fn a_second_scan_is_refused_in_the_drawer_while_one_runs(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    let (release, wait) = mpsc::channel::<()>();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_scan(
                &SLOT,
                move |_| {
                    let _ = wait.recv();
                    Err(cleanup::Error::Cancelled)
                },
                window,
                cx,
            );
            // Another window's drawer, or this one reopened too soon.
            view.start_cleanup_scan(&SLOT, |_| Err(cleanup::Error::Cancelled), window, cx);
        })
    });
    draw(cx);
    assert!(cx.debug_bounds("cleanup-failure").is_some());
    release.send(()).unwrap();
}

#[gpui::test]
fn a_remote_session_gets_the_failure_text_and_no_scan(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.live.local_daemon_peer = true;
            view.endpoints[0].connection.target = herdr_client::ConnectTarget::Ssh {
                target: "box".into(),
                session: "s".into(),
            };
        })
    });
    click(&view, cx);
    draw(cx);
    assert!(cx.debug_bounds("cleanup-failure").is_some());
    assert!(cx.debug_bounds("cleanup-progress").is_none());
    assert!(!SCAN.is_taken());
}

#[gpui::test]
fn opening_an_orchestrator_drawer_hides_the_scan(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.endpoints[0].connection.target = herdr_client::ConnectTarget::Local;
            if let Some(snapshot) = view.live.snapshot.as_mut() {
                let snapshot = Arc::make_mut(snapshot);
                snapshot.focused_workspace_id = Some("w0".into());
                for workspace in &mut snapshot.workspaces {
                    workspace.new_workspace_cwd = "/nonexistent/drawer-test".into();
                }
            }
        })
    });
    let (seen, observed) = mpsc::channel::<bool>();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_scan(
                &SLOT,
                move |job| {
                    let deadline = Instant::now() + Duration::from_secs(10);
                    while !job.cancel_flag().load(Ordering::Acquire) && Instant::now() < deadline {
                        std::thread::yield_now();
                    }
                    let _ = seen.send(job.cancel_flag().load(Ordering::Acquire));
                    Err(cleanup::Error::Cancelled)
                },
                window,
                cx,
            );
        })
    });
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.right_bar_click(Item::Notes, window, cx);
        })
    });
    cx.update(|_, cx| {
        let view = view.read(cx);
        assert!(view.cleanup_drawer.is_some() && view.shown_cleanup_drawer().is_none());
        assert!(view.orchestrator_popup.is_some());
    });
    assert!(observed.try_recv().is_err(), "hiding cancelled the scan");
    cx.update(|_, cx| view.update(cx, |view, cx| view.stop_cleanup(cx)));
    assert!(observed.recv_timeout(Duration::from_secs(10)).unwrap());
}
