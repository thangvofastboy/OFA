//! One clean up at a time in the app: a run claims before it scans or
//! removes, hands the claim on to the scan after its removal and to a drawer
//! that replaces its own, and lets it go once it settles.
use super::*;
use crate::housekeeping::{
    JobKind,
    run::{self, Phase, RunClaim, Start},
};
use std::sync::mpsc;

fn update<T>(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut HerdrWindow, &mut Window, &mut Context<HerdrWindow>) -> T,
) -> T {
    cx.update(|window, cx| view.update(cx, |view, cx| f(view, window, cx)))
}

/// Another window's run, holding the claim while it lives.
fn elsewhere() -> RunClaim {
    run::claim(Start {
        host: None,
        kind: JobKind::Files,
        phase: Phase::Removing,
        trigger: None,
        window: WindowId::from(u64::MAX),
        window_title: "OFA \u{2014} other".into(),
    })
    .unwrap()
}

/// An idle drawer on a report that still holds this window's claim, as one
/// does between its removal and the scan after it.
fn idle_with_claim(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> run::RunId {
    let report = report(Docker::Unavailable(Unavailable::NotInstalled));
    update(view, cx, |view, window, _| {
        view.seed_cleanup_report(&report, &[]);
        let claim = view.claim_cleanup_run(Phase::Worktrees, window);
        view.cleanup_drawer.as_mut().unwrap().claim = claim;
    });
    run::active().unwrap().id
}

#[gpui::test]
fn the_scan_after_a_removal_takes_its_claim_over(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    let id = idle_with_claim(&view, cx);
    let (release, hold) = mpsc::channel::<()>();
    update(&view, cx, |view, window, cx| {
        view.start_cleanup_scan(
            &SLOT,
            move |_| {
                let _ = hold.recv_timeout(Duration::from_secs(10));
                Ok(offered())
            },
            window,
            cx,
        );
    });
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert!(
            matches!(drawer.scan, Scan::Running { .. }),
            "it refused itself"
        );
        assert!(drawer.claim.is_some());
    });
    let running = run::active().unwrap();
    assert_eq!(running.id, id);
    assert_eq!(running.phase, Phase::Scanning);

    // Settled, the report blocks nothing.
    release.send(()).unwrap();
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer.as_ref().unwrap().listing().is_some()
        })
    });
    assert!(run::active().is_none());
    assert!(view.read_with(cx, |view, _| {
        view.cleanup_drawer.as_ref().unwrap().claim.is_none()
    }));
}

#[gpui::test]
fn a_replacing_drawer_takes_the_claim_only_if_it_runs(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let id = idle_with_claim(&view, cx);
    update(&view, cx, |view, window, cx| {
        let scan = Scan::Running {
            progress: Arc::default(),
            _cancel: Canceller(Arc::default()),
        };
        view.show_cleanup_drawer(CleanupDrawer::new(scan, None), window, cx);
    });
    assert!(view.read_with(cx, |view, _| {
        view.cleanup_drawer.as_ref().unwrap().claim.is_some()
    }));
    assert_eq!(run::active().unwrap().id, id);

    // A failed drawer runs nothing: the claim goes with the old one.
    update(&view, cx, |view, _, _| {
        view.cleanup_drawer.as_mut().unwrap().scan = Scan::Failed(Failure::NotLocal);
    });
    update(&view, cx, |view, window, cx| {
        view.show_cleanup_drawer(CleanupDrawer::failed(Failure::NotLocal), window, cx);
    });
    assert!(run::active().is_none());
}

#[gpui::test]
fn a_scan_refused_while_another_window_runs_names_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    let other = elsewhere();
    update(&view, cx, |view, window, cx| {
        view.start_cleanup_scan(&SLOT, |_| Ok(offered()), window, cx);
    });
    let text = view.read_with(cx, |view, _| {
        match &view.cleanup_drawer.as_ref().unwrap().scan {
            Scan::Failed(failure @ Failure::Claimed(_)) => failure.text(),
            _ => panic!("the scan was not refused"),
        }
    });
    assert!(text.contains("OFA \u{2014} other"), "{text}");
    assert!(!SLOT.is_taken(), "a refused scan never starts");
    drop(other);
}

#[gpui::test]
fn a_removal_refused_while_another_window_runs_names_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    update(&view, cx, |view, _, _| {
        crate::merged_cleanup::tests::merged_window(view);
        view.live.local_daemon_peer = true;
    });
    open_offered(&view, &SLOT, cx);
    let other = elsewhere();
    update(&view, cx, |view, window, cx| {
        view.ask_cleanup_removal(cx);
        view.confirm_cleanup_removal_with(
            &REMOVAL,
            |_, _| panic!("a refused removal ran"),
            removal::Wire::LIVE,
            window,
            cx,
        );
    });
    let notice = view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert!(drawer.removal.is_none());
        drawer.notice.as_ref().map(|notice| notice.failure.text())
    });
    assert!(notice.is_some_and(|text| text.contains("OFA \u{2014} other")));
    drop(other);
}

#[gpui::test]
fn closing_an_idle_drawer_lets_its_claim_go(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    idle_with_claim(&view, cx);
    update(&view, cx, |view, _, cx| view.close_cleanup_drawer(cx));
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_none()));
    assert!(run::active().is_none());
}
