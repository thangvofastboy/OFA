//! Which device a scan runs on: this machine's verified daemon scans here,
//! a connected SSH device is scanned through its own script, and only WSL
//! and other sockets are "not local". The fixtures here stand a fake device
//! in for the SSH host, so no test ever starts `ssh`.
use super::*;
use crate::{
    cleanup::{RemoteError, RemoteItem, RemoteScanned, Target, fixtures::FileId},
    state::ConnectionStatus,
};
use herdr_client::{
    ScriptLimits,
    protocol::{ClientShellPane, ClientShellSnapshot},
};
use std::{
    io::Write,
    sync::{Arc, Mutex, atomic::AtomicBool},
};

/// The SSH device the fixtures show, as its endpoint names it.
pub(super) const DEVICE: &str = "user@b";
/// A pane folder on the SSH device.
pub(super) const DEVICE_PANE: &str = "/home/u/app";
/// A pane folder on this machine, which nothing sent to the device holds.
pub(super) const LOCAL_PANE: &str = "/local/only";
/// Another SSH device, which no scan of [`DEVICE`] reads a pane of.
pub(super) const OTHER_DEVICE: &str = "user@c";

pub(super) fn update<T>(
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

pub(super) fn pane(snapshot: &ClientShellSnapshot, id: &str, cwd: &str) -> ClientShellPane {
    let workspace_id = snapshot.workspaces[0].workspace_id.clone();
    ClientShellPane {
        pane_id: id.into(),
        tab_id: format!("{workspace_id}:{id}"),
        workspace_id,
        label: None,
        cwd: Some(cwd.into()),
        foreground_cwd: None,
        focused: false,
        right_click_passthrough: false,
    }
}

/// Switches the window to the SSH device, not connected yet.
pub(super) fn show_device(view: &mut HerdrWindow, cx: &mut Context<HerdrWindow>) {
    // This machine's own daemon, with a pane of its own.
    view.live.local_daemon_peer = true;
    view.live.status = ConnectionStatus::Connected;
    let mut local = (**view.live.snapshot.as_ref().unwrap()).clone();
    local.panes.push(pane(&local, "here", LOCAL_PANE));
    view.live.snapshot = Some(Arc::new(local));
    view.endpoints[0].live = view.live.clone();
    // Leaving a connected endpoint needs one that can hand its surface over.
    view.endpoints[0].live.supports_surface = true;
    // Another Herdr session on the same device, and another device, both
    // disconnected until a test connects them.
    let saved = |id: &str, target: &str, session: &str| herdr_client::SavedHost {
        id: id.into(),
        label: id.into(),
        target: target.into(),
        session: session.into(),
        enabled: true,
    };
    let hosts = vec![
        saved("b", DEVICE, "default"),
        saved("b2", DEVICE, "work"),
        saved("c", OTHER_DEVICE, "default"),
    ];
    view.reconcile_catalog(hosts, Vec::new(), cx);
    assert!(view.select_endpoint("ssh:b", cx));
}

/// A window showing the SSH device, connected, on its own boot, with a
/// pane of its own; this machine's daemon has another.
pub(super) fn ssh_window(cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    let (view, cx) = drawer_window(cx);
    update(&view, cx, |view, _, cx| {
        let mut device = (**view.live.snapshot.as_ref().unwrap()).clone();
        show_device(view, cx);
        device.boot_id = "boot-b".into();
        device.panes = vec![pane(&device, "there", DEVICE_PANE)];
        view.live.snapshot = Some(Arc::new(device));
        view.live.status = ConnectionStatus::Connected;
        assert!(view.endpoint_snapshot(view.selected_endpoint).is_some());
    });
    (view, cx)
}

/// One output record, each field NUL-terminated, as the scripts print it.
pub(super) fn records(all: &[&[&str]]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for fields in all {
        for field in *fields {
            bytes.extend_from_slice(field.as_bytes());
            bytes.push(0);
        }
    }
    bytes
}

/// What a fake device was sent: each run's stdin.
pub(super) type Sent = Arc<Mutex<Vec<String>>>;

/// A fake SSH device: it keeps each run's stdin in `sent` and answers with
/// `answer(stdin)`. Nothing runs anywhere.
pub(super) fn device(
    sent: Sent,
    mut answer: impl FnMut(&str) -> Vec<u8>,
) -> impl FnMut(
    &str,
    &[u8],
    &mut (dyn Write + Send),
    ScriptLimits,
    &AtomicBool,
) -> herdr_client::Result<u64> {
    move |_body, input, output, _limits, _stop| {
        let input = String::from_utf8_lossy(input).into_owned();
        let bytes = answer(&input);
        sent.lock().unwrap().push(input);
        output
            .write_all(&bytes)
            .map_err(herdr_client::Error::ScriptOutput)?;
        Ok(bytes.len() as u64)
    }
}

/// The docker pin a fake device's scan answers with.
pub(super) const DOCKER_HOST: &str = "unix:///run/user/1000/docker.sock";
pub(super) const DOCKER_DAEMON: &str = "4HCU:YTFD:7Q3E";

/// A dangling image's id.
pub(super) fn image_id(n: u8) -> String {
    format!("sha256:{}", format!("{n:02x}").repeat(32))
}

/// The id the fake device names itself by.
pub(super) const DEVICE_ID: &str = "0123456789abcdef0123456789abcdef";

/// A Linux scan naming the device [`DEVICE_ID`], with `free` KiB free,
/// then `rest`.
pub(super) fn scan_answer(free: &str, rest: &[&[&str]]) -> Vec<u8> {
    let mut bytes = records(&[&["U", "Linux"], &["N", DEVICE_ID], &["F", free]]);
    bytes.extend(records(rest));
    bytes
}

/// The rows a device offers in the fixtures: `(row, path)`.
pub(super) fn dev_row(name: &str) -> (String, String) {
    let (n, suffix) = fixtures::remote_row(name);
    (n.to_string(), format!("/home/u/.cache/{suffix}"))
}

/// Scans the SSH device with a fake that answers `answer` and keeps what it
/// was sent in `sent`, under `slot`, until the drawer lists or fails.
pub(super) fn scan_device(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    slot: &'static Slot,
    sent: Sent,
    answer: Vec<u8>,
) {
    update(view, cx, |view, window, cx| {
        view.scan_cleanup_with(
            ScanOrigin::User,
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
        );
    });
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
fn a_disconnected_ssh_device_is_never_scanned_as_this_machine(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    update(&view, cx, |view, _, cx| show_device(view, cx));
    // Nothing reaches a device that is not connected, and no ssh starts.
    assert!(view.read_with(cx, |view, _| {
        view.endpoint_snapshot(view.selected_endpoint).is_none()
    }));
    open(&view, cx);
    view.read_with(cx, |view, _| {
        let drawer = view.shown_cleanup_drawer().unwrap();
        assert!(
            matches!(
                &drawer.scan,
                Scan::Failed(Failure::Scan(cleanup::Error::Remote(RemoteError::Unavailable { host })))
                    if host == DEVICE
            ),
            "a disconnected SSH device is refused with its own error"
        );
        assert!(drawer.pin.is_none(), "nothing may remove for it");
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
    // Once the device connects, scanning again can work.
    assert!(ssh.rescans());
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
