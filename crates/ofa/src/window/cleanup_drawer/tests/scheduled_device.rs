//! A scheduled job's run on an SSH device (section 9 of the auto plan):
//! only with SSH devices on and confirmed beside the scope that started
//! it; each device once, a disconnected one recorded skipped; a device
//! whose scan named no id, or whose every offer is in use, is skipped and
//! recorded with why before any pick; an automatic removal there runs
//! under the unattended trigger, which removes in small batches.
use super::{
    remote::{
        DEVICE, DOCKER_DAEMON, DOCKER_HOST, OTHER_DEVICE, Sent, dev_row, device, image_id, pane,
        records, scan_answer, scan_device, show_device, ssh_window, update,
    },
    scheduled::{DELAY, arm, toasts, wait},
    *,
};
use crate::window::cleanup_drawer::scheduled_device::next_device_with;
use crate::{
    cleanup::{Outcome, RemoteError, RemoteScanned, RemoteTrigger, RemoveProgress, Selection},
    config::AutoScopes,
    housekeeping::{self, HostSkip, Trigger, devices::Round, run},
    pull_request::Origin,
    state::ConnectionStatus,
};
use auto::AUTO_REMOVAL;
use cleanup::fixtures::AUTO_REMOTE_BATCH;
use removal::{Removal, Requester};
use std::sync::{Arc, atomic::AtomicBool, mpsc};

/// What an automatic removal was handed: its labels, the device trigger
/// and the pane folders it keeps out of.
type Handed = (Vec<String>, Option<RemoteTrigger>, Vec<String>);

fn schedule_and_ssh() -> AutoScopes {
    AutoScopes {
        schedule: true,
        ssh: true,
        ..AutoScopes::default()
    }
}

/// A window showing the SSH device, with the schedule and SSH devices on in
/// its config, whose automatic removal hands what it got to the receiver.
fn device_window<'a>(
    cx: &'a mut TestAppContext,
    removal: &'static Slot,
) -> (
    Entity<HerdrWindow>,
    &'a mut VisualTestContext,
    mpsc::Receiver<Handed>,
) {
    let (view, cx) = ssh_window(cx);
    update(&view, cx, |view, _, _| {
        view.config.cleanup.auto_every_hours = 24;
        view.config.cleanup.auto_ssh = true;
        view.config.cleanup.auto_delay_secs = DELAY;
    });
    let (given, received) = mpsc::channel();
    let run = move |selection: Selection, _: &Job<'_, Option<RemoveProgress>>| {
        let labels = selection
            .items()
            .iter()
            .map(|item| rows::label(item.target()))
            .collect();
        let open = selection.remote_open().unwrap_or_default().to_vec();
        let _ = given.send((labels, selection.remote_trigger(), open));
        Outcome {
            done: selection.items().to_vec(),
            ..Outcome::default()
        }
    };
    AUTO_REMOVAL.with(|seam| *seam.borrow_mut() = Some((removal, Box::new(run))));
    (view, cx, received)
}

/// A device offering a cache no program uses and a dangling image.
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

/// The same offer from a device whose scan named no id.
fn offered_unnamed() -> Vec<u8> {
    let (yarn, yarn_path) = dev_row("yarn");
    let mut answer = records(&[&["U", "Linux"], &["F", "64"]]);
    answer.extend(records(&[
        &["S", &yarn],
        &["R", &yarn, &yarn_path, "7", "9", "12", "0"],
    ]));
    answer
}

/// A device whose only offer a running program uses.
fn offered_in_use() -> Vec<u8> {
    let (yarn, yarn_path) = dev_row("yarn");
    scan_answer(
        "64",
        &[
            &["S", &yarn],
            &["R", &yarn, &yarn_path, "7", "9", "12", "1"],
        ],
    )
}

/// Starts the scheduled run on the shown device, scanned by a fake that
/// answers `answer` and keeps what it was sent in `sent`.
fn start(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    slot: &'static Slot,
    sent: Sent,
    answer: Vec<u8>,
) -> Result<(), HostSkip> {
    update(view, cx, |view, window, cx| {
        let index = view.selected_endpoint;
        view.start_device_auto_cleanup_with(
            Trigger::Schedule,
            index,
            slot,
            move |_,
                  open: &[String],
                  cancelled: &AtomicBool|
                  -> Result<RemoteScanned, RemoteError> {
                let mut run = device(sent, move |_| answer.clone());
                cleanup::scan_remote_with(&mut run, open, Duration::from_secs(30), cancelled)
            },
            window,
            cx,
        )
    })
}

/// Starts it and waits until its scan ended and any pick came back.
fn start_and_scan(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    slot: &'static Slot,
    sent: Sent,
    answer: Vec<u8>,
) {
    start(view, cx, slot, sent, answer).unwrap();
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer.as_ref().is_some_and(|drawer| {
                !matches!(drawer.scan, Scan::Running { .. })
                    && !matches!(drawer.ai_pick, Some(AiPickState::Running))
            })
        })
    });
    cx.run_until_parked();
}

fn counting_down(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| {
        matches!(
            view.cleanup_drawer.as_ref().and_then(|drawer| drawer.removal.as_ref()),
            Some(Removal::Pending(pending)) if pending.requester == Requester::Auto(Trigger::Schedule)
        )
    })
}

#[gpui::test]
fn a_device_run_counts_down_naming_the_device_then_removes_unattended(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = device_window(cx, &REMOVAL);
    arm(schedule_and_ssh());
    start_and_scan(&view, cx, &SLOT, Sent::default(), offered());
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert!(!drawer.visible, "it runs hidden");
        assert_eq!(drawer.device_label(), Some(DEVICE));
    });
    assert!(counting_down(&view, cx));
    let running = run::active().unwrap();
    assert_eq!(running.host.as_deref(), Some(DEVICE));
    assert_eq!(running.trigger, Some(Trigger::Schedule));
    let announced = toasts(&view, cx);
    assert!(
        announced.iter().any(|(_, body)| body.contains(DEVICE)),
        "{announced:?}"
    );
    wait(cx, DELAY);
    let (labels, trigger, _) = received.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(!labels.is_empty());
    // The unattended trigger, whose batches are AUTO_REMOTE_BATCH long.
    assert_eq!(trigger, Some(RemoteTrigger::Automatic));
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.summary.is_some())
        })
    });
    let recorded = run::take_pending();
    let [record] = &recorded[..] else {
        panic!("one run is recorded: {recorded:?}");
    };
    assert_eq!(record.host.as_deref(), Some(DEVICE));
    assert_eq!(record.skipped, None);
    assert_eq!(record.outcome, housekeeping::Outcome::Done);
}

#[gpui::test]
fn ssh_on_in_the_config_but_not_confirmed_deletes_nothing_there(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = device_window(cx, &REMOVAL);
    // The schedule confirmed: it does not stand in for SSH devices.
    arm(AutoScopes {
        schedule: true,
        ..AutoScopes::default()
    });
    start_and_scan(&view, cx, &SLOT, Sent::default(), offered());
    assert!(!counting_down(&view, cx));
    wait(cx, DELAY);
    assert!(received.try_recv().is_err());
    assert!(run::active().is_none());
    // Not armed when the pick came back: turned off, not cancelled.
    assert_turned_off_once();
}

/// One run is recorded, on the device, passed over as turned off.
fn assert_turned_off_once() {
    let recorded = run::take_pending();
    let [record] = &recorded[..] else {
        panic!("one skip is recorded: {recorded:?}");
    };
    assert_eq!(record.host.as_deref(), Some(DEVICE));
    assert_eq!(record.skipped, Some(HostSkip::TurnedOff));
    assert_eq!(record.outcome, housekeeping::Outcome::Done);
}

#[gpui::test]
fn ssh_turned_off_while_the_ai_picks_is_recorded_turned_off(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = device_window(cx, &REMOVAL);
    arm(schedule_and_ssh());
    auto::PICK_DELAY.with(|delay| delay.set(Some(Duration::from_secs(60))));
    start(&view, cx, &SLOT, Sent::default(), offered()).unwrap();
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| matches!(drawer.ai_pick, Some(AiPickState::Running)))
        })
    });
    update(&view, cx, |view, _, _| view.config.cleanup.auto_ssh = false);
    cx.executor().advance_clock(Duration::from_secs(61));
    cx.run_until_parked();
    assert!(!counting_down(&view, cx));
    wait(cx, DELAY);
    assert!(received.try_recv().is_err());
    assert!(run::active().is_none());
    assert_turned_off_once();
}

#[gpui::test]
fn ssh_off_in_the_config_deletes_nothing_there(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = device_window(cx, &REMOVAL);
    arm(schedule_and_ssh());
    update(&view, cx, |view, _, _| view.config.cleanup.auto_ssh = false);
    let sent = Sent::default();
    let refused = start(&view, cx, &SLOT, sent.clone(), offered());
    assert_eq!(refused, Err(HostSkip::TurnedOff));
    wait(cx, DELAY);
    // Not even scanned.
    assert!(sent.lock().unwrap().is_empty());
    assert!(received.try_recv().is_err());
    assert!(run::active().is_none());
}

#[gpui::test]
fn turning_ssh_off_during_the_countdown_stops_it(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = device_window(cx, &REMOVAL);
    arm(schedule_and_ssh());
    start_and_scan(&view, cx, &SLOT, Sent::default(), offered());
    assert!(counting_down(&view, cx));
    update(&view, cx, |view, _, cx| {
        view.config.cleanup.auto_ssh = false;
        view.auto_cleanup_config_changed(true, cx);
    });
    wait(cx, DELAY);
    assert!(received.try_recv().is_err());
    assert!(!counting_down(&view, cx));
}

#[gpui::test]
fn a_device_that_named_no_id_is_skipped_and_recorded_before_any_pick(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = device_window(cx, &REMOVAL);
    arm(schedule_and_ssh());
    let sent = Sent::default();
    start_and_scan(&view, cx, &SLOT, sent.clone(), offered_unnamed());
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert!(drawer.ai_pick.is_none(), "no pick");
        assert!(drawer.removal.is_none(), "no countdown");
    });
    wait(cx, DELAY);
    assert!(received.try_recv().is_err());
    // Only the scan reached the device.
    assert_eq!(sent.lock().unwrap().len(), 1);
    let recorded = run::take_pending();
    let [record] = &recorded[..] else {
        panic!("one skip is recorded: {recorded:?}");
    };
    assert_eq!(record.skipped, Some(HostSkip::Unidentified));
    assert_eq!(record.host.as_deref(), Some(DEVICE));
    assert!(run::active().is_none());
}

#[gpui::test]
fn a_device_whose_every_offer_is_in_use_is_skipped_as_in_use(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = device_window(cx, &REMOVAL);
    arm(schedule_and_ssh());
    start_and_scan(&view, cx, &SLOT, Sent::default(), offered_in_use());
    view.read_with(cx, |view, _| {
        assert!(view.cleanup_drawer.as_ref().unwrap().ai_pick.is_none());
    });
    assert!(received.try_recv().is_err());
    let recorded = run::take_pending();
    let [record] = &recorded[..] else {
        panic!("one skip is recorded: {recorded:?}");
    };
    assert_eq!(record.skipped, Some(HostSkip::InUse));
}

#[gpui::test]
fn a_drawer_that_shows_or_runs_is_never_replaced(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static OTHER: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _received) = device_window(cx, &REMOVAL);
    scan_device(&view, cx, &OTHER, Sent::default(), offered());
    let refused = start(&view, cx, &SLOT, Sent::default(), offered());
    assert_eq!(refused, Err(HostSkip::Busy));
}

/// The next device of `round`, asked outside any window's update as the
/// housekeeping loop asks; what started is pushed to `started`.
fn next_device(round: &mut Round, cx: &mut VisualTestContext, started: &mut Vec<Origin>) -> bool {
    cx.cx.update(|cx| {
        next_device_with(round, cx, |view, index, _, _| {
            started.push(view.endpoint_origin(index).unwrap());
            Ok(())
        })
    })
}

/// A window showing the SSH device, with the schedule and SSH devices on.
fn round_window(cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    let (view, cx) = ssh_window(cx);
    update(&view, cx, |view, _, _| {
        view.config.cleanup.auto_every_hours = 24;
        view.config.cleanup.auto_ssh = true;
    });
    (view, cx)
}

#[gpui::test]
fn each_device_goes_once_and_a_disconnected_one_is_recorded_skipped(cx: &mut TestAppContext) {
    let (_view, cx) = round_window(cx);
    let mut round = Round::default();
    let mut started = Vec::new();
    // The device shown, through one of its two sessions.
    assert!(next_device(&mut round, cx, &mut started));
    assert_eq!(started, [Origin::Ssh(DEVICE.into())]);
    // No window is connected to the other device: recorded, not started.
    assert!(!next_device(&mut round, cx, &mut started));
    assert_eq!(started.len(), 1);
    let recorded = run::take_pending();
    let [record] = &recorded[..] else {
        panic!("one skip is recorded: {recorded:?}");
    };
    assert_eq!(record.host.as_deref(), Some(OTHER_DEVICE));
    assert_eq!(record.skipped, Some(HostSkip::Disconnected));
    assert_eq!(record.trigger, Trigger::Schedule);
}

#[gpui::test]
fn a_disabled_device_is_left_out_of_the_round(cx: &mut TestAppContext) {
    let (view, cx) = round_window(cx);
    update(&view, cx, |view, _, _| {
        for endpoint in &mut view.endpoints {
            if endpoint.id == "ssh:c" {
                endpoint.enabled = false;
            }
        }
    });
    let mut round = Round::default();
    let mut started = Vec::new();
    assert!(next_device(&mut round, cx, &mut started));
    assert!(!next_device(&mut round, cx, &mut started));
    assert_eq!(started, [Origin::Ssh(DEVICE.into())]);
    assert!(run::take_pending().is_empty(), "nothing recorded for it");
}

#[gpui::test]
fn ssh_turned_off_since_the_job_began_ends_the_round_recording_each_device(
    cx: &mut TestAppContext,
) {
    let (view, cx) = round_window(cx);
    let mut round = Round::default();
    let mut started = Vec::new();
    // The first device ran; SSH devices are turned off before the next.
    assert!(next_device(&mut round, cx, &mut started));
    update(&view, cx, |view, _, _| view.config.cleanup.auto_ssh = false);
    assert!(!next_device(&mut round, cx, &mut started));
    assert_eq!(started, [Origin::Ssh(DEVICE.into())]);
    let recorded = run::take_pending();
    let [record] = &recorded[..] else {
        panic!("one skip is recorded: {recorded:?}");
    };
    assert_eq!(record.host.as_deref(), Some(OTHER_DEVICE));
    assert_eq!(record.skipped, Some(HostSkip::TurnedOff));
    // The round is over: nothing is recorded twice.
    assert!(!next_device(&mut round, cx, &mut started));
    assert!(run::take_pending().is_empty());
}

#[gpui::test]
fn a_hidden_device_run_while_this_machine_is_shown_removes_in_small_batches(
    cx: &mut TestAppContext,
) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _received) = device_window(cx, &REMOVAL);
    // This machine shown, the device still connected behind it.
    let ssh = update(&view, cx, |view, _, cx| {
        let ssh = view.selected_endpoint;
        let live = view.live.clone();
        view.live.supports_surface = true;
        let local = view.endpoints[0].id.clone();
        assert!(view.select_endpoint(&local, cx));
        view.endpoints[ssh].live = live;
        ssh
    });
    // More dangling images than one unattended batch takes.
    let images: Vec<String> = (0..=AUTO_REMOTE_BATCH as u8).map(image_id).collect();
    let mut rows: Vec<Vec<String>> =
        vec![vec!["P".into(), DOCKER_HOST.into(), DOCKER_DAEMON.into()]];
    rows.extend(
        images
            .iter()
            .map(|id| vec!["I".into(), id.clone(), "4096".into()]),
    );
    let rows: Vec<Vec<&str>> = rows
        .iter()
        .map(|row| row.iter().map(String::as_str).collect())
        .collect();
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
    let answer = scan_answer("64", &rows);
    let removed = Sent::default();
    let to_device = removed.clone();
    let run = move |selection: Selection, job: &Job<'_, Option<RemoveProgress>>| -> Outcome {
        let mut run = device(to_device, all_done);
        cleanup::remove_remote_through(selection, &mut run, job.cancel_flag())
    };
    AUTO_REMOVAL.with(|seam| *seam.borrow_mut() = Some((&REMOVAL, Box::new(run))));
    arm(schedule_and_ssh());
    update(&view, cx, |view, window, cx| {
        view.start_device_auto_cleanup_with(
            Trigger::Schedule,
            ssh,
            &SLOT,
            move |_,
                  open: &[String],
                  cancelled: &AtomicBool|
                  -> Result<RemoteScanned, RemoteError> {
                let mut run = device(Sent::default(), move |_| answer.clone());
                cleanup::scan_remote_with(&mut run, open, Duration::from_secs(30), cancelled)
            },
            window,
            cx,
        )
    })
    .unwrap();
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| matches!(drawer.removal, Some(Removal::Pending(_))))
        })
    });
    assert_eq!(update(&view, cx, |view, _, _| view.selected_endpoint), 0);
    wait(cx, DELAY);
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.summary.is_some())
        })
    });
    let batches = removed.lock().unwrap().clone();
    let sizes: Vec<usize> = batches
        .iter()
        .map(|input| input.lines().filter(|line| line.starts_with("M ")).count())
        .collect();
    assert_eq!(sizes.iter().sum::<usize>(), images.len(), "{sizes:?}");
    assert!(sizes.len() >= 2, "{sizes:?}");
    assert!(
        sizes.iter().all(|size| *size <= AUTO_REMOTE_BATCH),
        "{sizes:?}"
    );
}

/// Every item sent removed, then 100 KiB free.
fn all_done(input: &str) -> Vec<u8> {
    let mut out = records(&[&["U", "Linux"]]);
    for line in input.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let kib = match fields[0] {
            "D" => fields[5],
            "M" | "C" => fields[2],
            _ => continue,
        };
        out.extend(records(&[
            &["S", fields[1]],
            &["E", fields[1], "done", kib],
        ]));
    }
    out.extend(records(&[&["F", "100"]]));
    out
}

#[gpui::test]
fn after_a_scan_of_a_device_it_runs_with_after_scan_and_ssh_confirmed(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = device_window(cx, &REMOVAL);
    update(&view, cx, |view, _, _| {
        view.config.cleanup.auto_after_scan = true;
        view.config.cleanup.auto_every_hours = 0;
    });
    arm(AutoScopes {
        after_scan: true,
        ssh: true,
        ..AutoScopes::default()
    });
    scan_device(&view, cx, &SLOT, Sent::default(), offered());
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.after_scan_pending())
        })
    });
    let delay = Requester::Auto(Trigger::AfterScan).delay(DELAY);
    wait(cx, delay);
    let (labels, trigger, _) = received.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(!labels.is_empty());
    assert_eq!(trigger, Some(RemoteTrigger::Automatic));
}

/// With every scope on and confirmed, an automatic run `trigger` starts is
/// refused on the scanned device: no countdown, nothing removed.
fn never_counts_down_on_a_device(
    cx: &mut TestAppContext,
    slots: (&'static Slot, &'static Slot),
    trigger: Trigger,
) {
    let (scan, removal) = slots;
    let (view, cx, received) = device_window(cx, removal);
    // No after-scan in the config, so the person's scan starts nothing.
    arm(AutoScopes {
        after_scan: true,
        schedule: true,
        ssh: true,
    });
    scan_device(&view, cx, scan, Sent::default(), offered());
    let requester = Requester::Auto(trigger);
    let scopes = update(&view, cx, |view, _, _| view.config.cleanup.auto_scopes());
    assert_eq!(
        super::super::remote::device_trigger(&requester, scopes),
        None
    );
    assert_eq!(
        super::super::remote::device_trigger(&Requester::Auto(Trigger::Schedule), scopes),
        Some(RemoteTrigger::Automatic)
    );
    let refused = update(&view, cx, |view, window, cx| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        let ids = (0..drawer.listing().unwrap().items().len()).collect();
        let scan = cleanup::ScanRef {
            id: drawer.scan_id.unwrap(),
            window: window.window_handle().window_id().as_u64(),
        };
        view.start_cleanup_countdown(
            requester.clone(),
            scan,
            ids,
            removal,
            |_, _| Outcome::default(),
            removal::Wire::LIVE,
            window,
            cx,
        )
    });
    assert!(matches!(
        refused.map_err(|refusal| refusal.into_phone()),
        Err(cleanup::PhoneRefusal::NotLocal)
    ));
    wait(cx, DELAY);
    assert!(received.try_recv().is_err());
}

#[gpui::test]
fn a_phone_run_now_never_counts_down_on_a_device(cx: &mut TestAppContext) {
    // A phone's run now is this machine's; a phone itself never removes
    // on a device either.
    assert_eq!(
        super::super::remote::device_trigger(&Requester::Phone("Pixel".into()), schedule_and_ssh()),
        None
    );
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    never_counts_down_on_a_device(
        cx,
        (&SLOT, &REMOVAL),
        Trigger::PhoneRunNow {
            device_id: "pixel".into(),
        },
    );
}

#[gpui::test]
fn settings_run_now_never_counts_down_on_a_device(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    // Junk process clean up's alone.
    never_counts_down_on_a_device(cx, (&SLOT, &REMOVAL), Trigger::RunNow);
}

#[gpui::test]
fn the_device_s_panes_in_another_window_are_kept_out_of_too(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    const ELSEWHERE: &str = "/home/u/elsewhere";
    let (view, cx, received) = device_window(cx, &REMOVAL);
    let other = cx.add_window(fixture_window);
    other
        .update(cx, |view, _, cx| {
            let mut device = (**view.live.snapshot.as_ref().unwrap()).clone();
            show_device(view, cx);
            device.boot_id = "boot-b".into();
            device.panes = vec![pane(&device, "else", ELSEWHERE)];
            view.live.snapshot = Some(Arc::new(device));
            view.live.status = ConnectionStatus::Connected;
        })
        .unwrap();
    arm(schedule_and_ssh());
    let sent = Sent::default();
    start_and_scan(&view, cx, &SLOT, sent.clone(), offered());
    // The scan was told of it.
    let scanned = sent.lock().unwrap()[0].clone();
    assert!(scanned.contains(&format!("O {ELSEWHERE}\n")), "{scanned:?}");
    wait(cx, DELAY);
    // And so was the removal.
    let (_, _, open) = received.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(open.iter().any(|folder| folder == ELSEWHERE), "{open:?}");
}

/// Starts the scheduled run on the shown device with a scan that fails as
/// `failed` does, and waits for it to end.
fn start_failing(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    slot: &'static Slot,
    failed: fn() -> RemoteError,
) {
    update(view, cx, |view, window, cx| {
        let index = view.selected_endpoint;
        view.start_device_auto_cleanup_with(
            Trigger::Schedule,
            index,
            slot,
            move |_, _: &[String], _: &AtomicBool| -> Result<RemoteScanned, RemoteError> {
                Err(failed())
            },
            window,
            cx,
        )
    })
    .unwrap();
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| !matches!(drawer.scan, Scan::Running { .. }))
        })
    });
    cx.run_until_parked();
}

#[gpui::test]
fn a_device_whose_scan_failed_is_recorded_unreachable_once(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = device_window(cx, &REMOVAL);
    arm(schedule_and_ssh());
    start_failing(&view, cx, &SLOT, || RemoteError::NotLinux {
        uname: "Darwin".into(),
    });
    assert!(received.try_recv().is_err());
    let recorded = run::take_pending();
    let [record] = &recorded[..] else {
        panic!("one skip is recorded: {recorded:?}");
    };
    assert_eq!(record.skipped, Some(HostSkip::Unreachable));
    assert_eq!(record.outcome, housekeeping::Outcome::Done);
    assert_eq!(record.host.as_deref(), Some(DEVICE));
    assert!(run::active().is_none());
}

#[gpui::test]
fn a_device_scan_that_was_stopped_is_recorded_cancelled(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _received) = device_window(cx, &REMOVAL);
    arm(schedule_and_ssh());
    start_failing(&view, cx, &SLOT, || RemoteError::Cancelled);
    let recorded = run::take_pending();
    let [record] = &recorded[..] else {
        panic!("one run is recorded: {recorded:?}");
    };
    assert_eq!(record.outcome, housekeeping::Outcome::Cancelled);
    assert_eq!(record.skipped, None);
}

#[gpui::test]
fn an_unarmed_run_records_turned_off_not_a_device_it_could_not_pin(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = device_window(cx, &REMOVAL);
    // SSH devices on in the config, never confirmed.
    arm(AutoScopes {
        schedule: true,
        ..AutoScopes::default()
    });
    start_and_scan(&view, cx, &SLOT, Sent::default(), offered_unnamed());
    assert!(received.try_recv().is_err());
    // Why the device could not be pinned waits for an armed record.
    assert_turned_off_once();
}

#[gpui::test]
fn a_hidden_report_someone_scanned_is_never_replaced(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static OTHER: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _received) = device_window(cx, &REMOVAL);
    scan_device(&view, cx, &OTHER, Sent::default(), offered());
    update(&view, cx, |view, _, _| {
        view.cleanup_drawer.as_mut().unwrap().visible = false
    });
    arm(schedule_and_ssh());
    let sent = Sent::default();
    let refused = start(&view, cx, &SLOT, sent.clone(), offered());
    assert_eq!(refused, Err(HostSkip::Busy));
    assert!(sent.lock().unwrap().is_empty());
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.cleanup_drawer.as_ref().unwrap().origin,
            ScanOrigin::User
        );
    });
}

#[gpui::test]
fn a_scan_slot_in_use_is_busy_with_no_record(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _received) = device_window(cx, &REMOVAL);
    arm(schedule_and_ssh());
    let _taken = SLOT.claim().unwrap();
    let refused = start(&view, cx, &SLOT, Sent::default(), offered());
    assert_eq!(refused, Err(HostSkip::Busy));
    assert!(run::take_pending().is_empty(), "the round records it once");
    assert!(run::active().is_none());
}

#[gpui::test]
fn after_a_cancelled_run_every_device_is_recorded_cancelled_untouched(cx: &mut TestAppContext) {
    let (view, cx) = round_window(cx);
    // The job's run on this machine, cancelled.
    let local = update(&view, cx, |view, window, _| {
        view.claim_cleanup_run_by(Phase::Scanning, Some(Trigger::Schedule), None, window)
            .unwrap()
            .id()
    });
    let mut round = Round::after(local);
    let mut started = Vec::new();
    assert!(!next_device(&mut round, cx, &mut started));
    assert!(started.is_empty(), "nothing is contacted");
    let recorded = run::take_pending();
    let skipped: Vec<_> = recorded
        .iter()
        .filter_map(|record| Some((record.host.clone()?, record.skipped?)))
        .collect();
    assert_eq!(
        skipped,
        [DEVICE, OTHER_DEVICE].map(|host| (host.to_owned(), HostSkip::Cancelled))
    );
}
