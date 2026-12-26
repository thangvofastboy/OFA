//! Which device a scan runs on: this machine's verified daemon scans here,
//! an SSH device gets its own answer and never this machine's scan, and
//! only WSL and other sockets are "not local".
use super::*;
use crate::cleanup::{RemoteError, RemoteItem, Target, fixtures::FileId};

fn update<T>(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut HerdrWindow, &mut Window, &mut Context<HerdrWindow>) -> T,
) -> T {
    cx.update(|window, cx| view.update(cx, |view, cx| f(view, window, cx)))
}

fn open(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    update(view, cx, |view, window, cx| {
        view.toggle_cleanup_drawer(window, cx)
    });
}

#[gpui::test]
fn an_ssh_device_is_never_scanned_as_this_machine(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    update(&view, cx, |view, _, cx| {
        // This machine's own daemon, so only the switch decides.
        view.live.local_daemon_peer = true;
        view.endpoints[0].live = view.live.clone();
        view.endpoints[0].live.supports_surface = true;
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
    open(&view, cx);
    view.read_with(cx, |view, _| {
        let drawer = view.shown_cleanup_drawer().unwrap();
        assert!(
            matches!(
                &drawer.scan,
                Scan::Failed(Failure::Scan(cleanup::Error::Remote(RemoteError::Unavailable { host })))
                    if host == "user@b"
            ),
            "an SSH device is refused with its own error"
        );
        assert!(drawer.pin.is_none(), "nothing may remove for it yet");
    });
}

#[gpui::test]
fn a_socket_session_is_not_local(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    // The fixture's session is a socket, not this machine's verified daemon.
    open(&view, cx);
    view.read_with(cx, |view, _| {
        let drawer = view.shown_cleanup_drawer().unwrap();
        assert!(matches!(drawer.scan, Scan::Failed(Failure::NotLocal)));
    });
}

#[gpui::test]
fn a_wsl_session_is_not_local(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    update(&view, cx, |view, _, _| {
        view.endpoints[0].connection.target = herdr_client::ConnectTarget::Wsl {
            distro: "Ubuntu".into(),
            session: "default".into(),
        };
    });
    open(&view, cx);
    view.read_with(cx, |view, _| {
        let drawer = view.shown_cleanup_drawer().unwrap();
        assert!(matches!(drawer.scan, Scan::Failed(Failure::NotLocal)));
    });
}

#[test]
fn an_ssh_device_s_items_start_ticked_unless_a_program_uses_them() {
    let target = |item: RemoteItem| fixtures::remote_item(item).target().clone();
    let dev_cache = |busy| RemoteItem::DevCache {
        busy,
        file: FileId { dev: 1, ino: 2 },
        kib: 8,
        path: "/home/u/.cache/pip".into(),
        row: "pip",
    };
    let image = RemoteItem::Image {
        id: format!("sha256:{}", "c".repeat(64)),
        kib: 4,
    };
    assert!(pick::ticked_by_default(&target(dev_cache(false)), false));
    assert!(!pick::ticked_by_default(&target(dev_cache(true)), false));
    assert!(pick::ticked_by_default(&target(image), false));
    assert!(pick::ticked_by_default(
        &target(RemoteItem::BuildCache { kib: 1 }),
        false
    ));
    assert!(matches!(target(dev_cache(false)), Target::Remote(_)));
}

#[test]
fn a_phone_never_removes_on_an_ssh_device() {
    let item = RemoteItem::BuildCache { kib: 1 };
    let target = fixtures::remote_item(item).target().clone();
    assert!(!phone::lines::from_phone(&target, false));
}

#[test]
fn scanning_again_is_offered_only_where_it_could_end_otherwise() {
    let ssh = Failure::Scan(cleanup::Error::Remote(RemoteError::Unavailable {
        host: "user@b".into(),
    }));
    assert!(!ssh.rescans());
    assert!(!Failure::NotLocal.rescans());
    assert!(Failure::Stopped.rescans());
    assert!(
        super::super::remote::scan_text(match &ssh {
            Failure::Scan(error) => error,
            _ => unreachable!(),
        })
        .contains("user@b")
    );
}
