//! The device a run is pinned to decides what it reads: every Herdr
//! session of that SSH device gives its pane folders, no other device's
//! does, and a rescan stays on the pinned device whatever is shown now.
use super::{
    remote::{
        DEVICE_PANE, OTHER_DEVICE, Sent, dev_row, device, pane, scan_answer, scan_device,
        ssh_window, update,
    },
    *,
};

static FOLDERS_SLOT: Slot = Slot::new();
static RESCAN_SLOT: Slot = Slot::new();

const SESSION_PANE: &str = "/home/u/other-session";
const OTHER_PANE: &str = "/home/c/elsewhere";

fn offered() -> Vec<u8> {
    let (yarn, yarn_path) = dev_row("yarn");
    scan_answer(
        "64",
        &[
            &["S", &yarn],
            &["R", &yarn, &yarn_path, "7", "9", "12", "0"],
        ],
    )
}

/// Connects endpoint `id` with one pane in `cwd`.
fn connect(view: &mut HerdrWindow, id: &str, cwd: &str) {
    let index = view
        .endpoints
        .iter()
        .position(|endpoint| endpoint.id == id)
        .unwrap();
    let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
    snapshot.boot_id = format!("boot-{id}");
    snapshot.panes = vec![pane(&snapshot, id, cwd)];
    let live = &mut view.endpoints[index].live;
    live.snapshot = Some(Arc::new(snapshot));
    live.status = crate::state::ConnectionStatus::Connected;
}

#[gpui::test]
fn every_session_of_the_device_gives_its_panes_and_no_other_device_does(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    update(&view, cx, |view, _, _| {
        connect(view, "ssh:b2", SESSION_PANE);
        connect(view, "ssh:c", OTHER_PANE);
        assert!(
            matches!(view.endpoint_origin(view.endpoints.len() - 1), Some(crate::pull_request::Origin::Ssh(target)) if target == OTHER_DEVICE)
        );
    });
    let sent = Sent::default();
    scan_device(&view, cx, &FOLDERS_SLOT, sent.clone(), offered());
    assert_eq!(
        sent.lock().unwrap()[0],
        format!("O {DEVICE_PANE}\nO {SESSION_PANE}\n")
    );
}

#[gpui::test]
fn a_rescan_stays_on_the_pinned_device(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &RESCAN_SLOT, Sent::default(), offered());
    update(&view, cx, |view, _, _| {
        let shown = view.selected_endpoint;
        assert_ne!(shown, 0);
        assert_eq!(view.cleanup_scan_index(ScanOrigin::Rescan), shown);
        // This machine shown now: a rescan still covers the device; a scan
        // the person starts covers what is shown.
        view.selected_endpoint = 0;
        assert_eq!(view.cleanup_scan_index(ScanOrigin::Rescan), shown);
        assert_eq!(view.cleanup_scan_index(ScanOrigin::User), 0);
    });
}

#[gpui::test]
fn a_rescan_while_this_machine_is_shown_scans_the_pinned_device(cx: &mut TestAppContext) {
    static SHOWN_SLOT: Slot = Slot::new();
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &SHOWN_SLOT, Sent::default(), offered());
    let ssh = update(&view, cx, |view, _, cx| {
        let ssh = view.selected_endpoint;
        let live = view.live.clone();
        // Put away while its removal ran: hidden, the list kept, so the
        // switch leaves it and a later rescan follows its pin.
        view.cleanup_drawer.as_mut().unwrap().visible = false;
        view.live.supports_surface = true;
        let local = view.endpoints[0].id.clone();
        assert!(view.select_endpoint(&local, cx));
        // The device stays connected while this machine is shown.
        view.endpoints[ssh].live = live;
        assert_eq!(view.selected_endpoint, 0);
        let pin = view.cleanup_drawer.as_ref().unwrap().pin.as_ref().unwrap();
        assert_eq!(pin.endpoint_id, view.endpoints[ssh].id);
        ssh
    });
    let sent = Sent::default();
    let to_device = sent.clone();
    update(&view, cx, |view, window, cx| {
        view.scan_cleanup_with(
            ScanOrigin::Rescan,
            &SHOWN_SLOT,
            move |_, open: &[String], cancelled: &AtomicBool| {
                let mut run = device(to_device, |_| offered());
                cleanup::scan_remote_with(&mut run, open, Duration::from_secs(30), cancelled)
            },
            window,
            cx,
        );
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| !matches!(drawer.scan, Scan::Running { .. }))
        })
    });
    assert_eq!(
        sent.lock().unwrap().as_slice(),
        [format!("O {DEVICE_PANE}\n")]
    );
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert_eq!(
            drawer.pin.as_ref().unwrap().endpoint_id,
            view.endpoints[ssh].id
        );
        assert!(drawer.listing().unwrap().device().is_some());
    });
}
