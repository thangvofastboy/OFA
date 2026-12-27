//! What a phone and `ofa cleanup status` are told of the device a scan ran
//! on: the drawer's pin names it, whatever endpoint the window shows now,
//! and a scan of this machine names none.
use super::{
    remote::{DEVICE, Sent, dev_row, scan_answer, scan_device, ssh_window, update},
    *,
};

fn offered() -> Vec<u8> {
    let (row, path) = dev_row("yarn");
    scan_answer(
        "64",
        &[&["S", &row], &["R", &row, &path, "7", "9", "12", "0"]],
    )
}

#[gpui::test]
fn the_device_scanned_is_named_while_this_machine_is_shown(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &SLOT, Sent::default(), offered());
    update(&view, cx, |view, window, cx| {
        assert_eq!(view.control_cleanup_host().as_deref(), Some(DEVICE));
        assert_eq!(
            view.phone_cleanup_view(window).host.as_deref(),
            Some(DEVICE)
        );
        // Hidden, so the switch keeps it; the host follows the pin.
        view.cleanup_drawer.as_mut().unwrap().visible = false;
        view.live.supports_surface = true;
        let local = view.endpoints[0].id.clone();
        assert!(view.select_endpoint(&local, cx));
        assert_eq!(view.selected_endpoint, 0);
        assert_eq!(view.control_cleanup_host().as_deref(), Some(DEVICE));
        assert_eq!(
            view.phone_cleanup_view(window).host.as_deref(),
            Some(DEVICE)
        );
    });
}

#[gpui::test]
fn a_scan_of_this_machine_names_no_device_while_one_is_shown(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    update(&view, cx, |view, window, _| {
        assert_eq!(view.control_cleanup_host(), None, "no drawer");
        view.seed_cleanup_report(&report(Docker::Unavailable(Unavailable::NotInstalled)), &[]);
        // Pinned to this machine's endpoint while the device is selected.
        let pin = view.cleanup_pin_at(0);
        assert!(pin.is_some());
        view.cleanup_drawer.as_mut().unwrap().pin = pin;
        assert_ne!(view.selected_endpoint, 0);
        assert_eq!(view.control_cleanup_host(), None);
        let phone = serde_json::to_value(view.phone_cleanup_view(window)).unwrap();
        assert!(phone.get("host").is_none(), "{phone}");
    });
}
