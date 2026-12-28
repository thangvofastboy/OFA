//! On an SSH device only the person at the computer removes, and an
//! automatic run only while its scope and SSH devices are on: with SSH
//! devices off (the default) no phone, no automatic run after a scan, no
//! scheduled run and no countdown reaches that device's remover, each
//! refused on its own. `scheduled_device` covers them on.
use super::{
    remote::{
        DOCKER_DAEMON, DOCKER_HOST, Sent, dev_row, device, image_id, scan_answer, scan_device,
        ssh_window, update,
    },
    *,
};
use crate::{
    cleanup::{Outcome, PhoneRefusal, PhoneRequest, RemoveProgress, ScanRef, Selection},
    config::AutoScopes,
    housekeeping::{
        Trigger,
        state::{Found, Read, State},
    },
    pull_request::Origin,
};
use auto::{AUTO_REMOVAL, CONSENT};
use removal::{Requester, Wire};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

static PHONE_SLOT: Slot = Slot::new();
static AFTER_SLOT: Slot = Slot::new();
static COUNTDOWN_SLOT: Slot = Slot::new();
static START_SLOT: Slot = Slot::new();
static BOOT_SLOT: Slot = Slot::new();
static DISCONNECT_SLOT: Slot = Slot::new();
static SCHEDULE_SLOT: Slot = Slot::new();

fn offered() -> Vec<u8> {
    let (yarn, yarn_path) = dev_row("yarn");
    scan_answer(
        "64",
        &[
            &["S", &yarn],
            &["R", &yarn, &yarn_path, "7", "9", "12", "0"],
            &["P", DOCKER_HOST, DOCKER_DAEMON],
            &["I", &image_id(1), "4096"],
        ],
    )
}

/// A removal that only notes it was reached.
fn reached(
    flag: &Arc<AtomicBool>,
) -> impl FnOnce(Selection, &Job<'_, Option<RemoveProgress>>) -> Outcome + Send + 'static {
    let flag = flag.clone();
    move |_, _| {
        flag.store(true, Ordering::SeqCst);
        Outcome::default()
    }
}

/// Every item of the drawer's list, by index.
fn all_ids(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Vec<usize> {
    view.read_with(cx, |view, _| {
        let listing = view.cleanup_drawer.as_ref().unwrap().listing().unwrap();
        (0..listing.items().len()).collect()
    })
}

fn scan_ref(view: &HerdrWindow, window: &Window) -> ScanRef {
    ScanRef {
        id: view.cleanup_drawer.as_ref().unwrap().scan_id.unwrap(),
        window: window.window_handle().window_id().as_u64(),
    }
}

fn nothing_waits(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| {
        view.cleanup_drawer
            .as_ref()
            .is_some_and(|drawer| drawer.removal.is_none())
    })
}

#[gpui::test]
fn a_phone_never_removes_on_an_ssh_device(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &PHONE_SLOT, Sent::default(), offered());
    let ids = all_ids(&view, cx);
    let flag = Arc::new(AtomicBool::new(false));
    let refused = update(&view, cx, |view, window, cx| {
        let request = PhoneRequest {
            device: "Pixel".into(),
            ids,
            scan: scan_ref(view, window),
        };
        view.phone_cleanup_remove_with(request, &PHONE_SLOT, reached(&flag), Wire::LIVE, window, cx)
    });
    // Its own words: the person at the computer confirms it.
    let Err(refusal) = refused else {
        panic!("refused");
    };
    assert!(matches!(refusal, PhoneRefusal::SshDevice), "{refusal:?}");
    assert_eq!(
        refusal.to_string(),
        "Confirm a clean up on an SSH device at the computer"
    );
    assert_eq!(refusal.code(), "ssh_device");
    assert!(nothing_waits(&view, cx));
    assert!(!flag.load(Ordering::SeqCst));
}

#[gpui::test]
fn no_automatic_countdown_starts_for_an_ssh_device(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &COUNTDOWN_SLOT, Sent::default(), offered());
    let ids = all_ids(&view, cx);
    let flag = Arc::new(AtomicBool::new(false));
    for requester in [
        Requester::Auto(Trigger::Schedule),
        Requester::Auto(Trigger::AfterScan),
    ] {
        let refused = update(&view, cx, |view, window, cx| {
            let scan = scan_ref(view, window);
            view.start_cleanup_countdown(
                requester.clone(),
                scan,
                ids.clone(),
                &COUNTDOWN_SLOT,
                reached(&flag),
                Wire::LIVE,
                window,
                cx,
            )
        });
        assert!(
            matches!(
                refused.map_err(|refusal| refusal.into_phone()),
                Err(PhoneRefusal::NotLocal)
            ),
            "{requester:?}"
        );
        assert!(nothing_waits(&view, cx), "{requester:?}");
    }
    assert!(!flag.load(Ordering::SeqCst));
}

#[gpui::test]
fn a_start_for_anyone_but_the_person_is_refused(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &START_SLOT, Sent::default(), offered());
    let flag = Arc::new(AtomicBool::new(false));
    for requester in [
        Requester::Auto(Trigger::Schedule),
        Requester::Auto(Trigger::AfterScan),
        Requester::Phone("Pixel".into()),
    ] {
        let refused = update(&view, cx, |view, window, cx| {
            let items = view
                .cleanup_drawer
                .as_ref()
                .unwrap()
                .listing()
                .unwrap()
                .items()
                .to_vec();
            view.start_cleanup_from(
                items,
                requester.clone(),
                &START_SLOT,
                reached(&flag),
                Wire::LIVE,
                window,
                cx,
            )
        });
        let phone = matches!(requester, Requester::Phone(_));
        assert!(
            match refused {
                Err(PhoneRefusal::SshDevice) => phone,
                Err(PhoneRefusal::NotLocal) => !phone,
                _ => false,
            },
            "{requester:?}: {refused:?}"
        );
        assert!(nothing_waits(&view, cx), "{requester:?}");
    }
    assert!(!flag.load(Ordering::SeqCst));
}

#[gpui::test]
fn no_automatic_run_follows_a_scan_of_an_ssh_device(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    update(&view, cx, |view, _, _| {
        view.config.cleanup.auto_after_scan = true
    });
    let mut state = State::default();
    let scopes = AutoScopes {
        after_scan: true,
        ..AutoScopes::default()
    };
    state.grant_settings(scopes, chrono::Utc::now());
    CONSENT.with(|consent| {
        *consent.borrow_mut() = Some(Read {
            found: Found::Ok,
            state,
        })
    });
    let flag = Arc::new(AtomicBool::new(false));
    AUTO_REMOVAL.with(|seam| *seam.borrow_mut() = Some((&AFTER_SLOT, Box::new(reached(&flag)))));
    scan_device(&view, cx, &AFTER_SLOT, Sent::default(), offered());
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert!(drawer.ai_pick.is_none(), "no pick starts");
        assert!(drawer.removal.is_none());
    });
    for _ in 0..5 {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
    assert!(nothing_waits(&view, cx));
    assert!(
        AUTO_REMOVAL.with(|seam| seam.borrow().is_some()),
        "no automatic removal was started"
    );
    assert!(!flag.load(Ordering::SeqCst));
}

#[gpui::test]
fn a_scheduled_run_scans_this_machine_even_while_a_device_is_shown(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    update(&view, cx, |view, window, cx| {
        view.start_auto_cleanup_with(
            Trigger::Schedule,
            &SCHEDULE_SLOT,
            |_| Ok(offered_here()),
            window,
            cx,
        )
        .unwrap();
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert_eq!(drawer.pin.as_ref().unwrap().origin, Origin::Local);
        assert!(drawer.device_label().is_none());
    });
}

/// What this machine's scan offers, as the shared fixture has it.
fn offered_here() -> Scanned {
    super::offered()
}

/// After a scan of the device, `drift` changes it; the person's confirmed
/// removal then reaches no device at all.
fn removal_after(
    cx: &mut TestAppContext,
    slot: &'static Slot,
    drift: impl FnOnce(&mut HerdrWindow),
) {
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, slot, Sent::default(), offered());
    update(&view, cx, |view, _, _| drift(view));
    let sent = Sent::default();
    let refused = update(&view, cx, |view, window, cx| {
        let items = view
            .cleanup_drawer
            .as_ref()
            .unwrap()
            .listing()
            .unwrap()
            .chosen();
        let to_device = sent.clone();
        let run = move |selection: Selection, job: &Job<'_, Option<RemoveProgress>>| {
            let mut run = device(to_device, |_| Vec::new());
            cleanup::remove_remote_through(selection, &mut run, job.cancel_flag())
        };
        view.start_cleanup_from(items, Requester::Desktop, slot, run, Wire::LIVE, window, cx)
    });
    cx.run_until_parked();
    assert!(refused.is_err(), "{refused:?}");
    assert!(nothing_waits(&view, cx));
    assert!(sent.lock().unwrap().is_empty(), "nothing reached a device");
}

#[gpui::test]
fn a_device_that_restarted_since_its_scan_removes_nothing(cx: &mut TestAppContext) {
    removal_after(cx, &BOOT_SLOT, |view| {
        let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
        snapshot.boot_id = "boot-c".into();
        view.live.snapshot = Some(Arc::new(snapshot));
    });
}

#[gpui::test]
fn a_device_that_disconnected_since_its_scan_removes_nothing(cx: &mut TestAppContext) {
    removal_after(cx, &DISCONNECT_SLOT, |view| {
        view.live.status = crate::state::ConnectionStatus::Disconnected
    });
}
