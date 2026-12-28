use crate::junk::panes::{Endpoint, PaneSets, View};
use herdr_client::ConnectTarget;
use std::path::{Path, PathBuf};

pub(super) fn session(name: &str) -> ConnectTarget {
    ConnectTarget::Session {
        name: name.to_owned(),
        development: false,
    }
}

/// The API socket a pane of `target`'s daemon names in
/// `HERDR_SOCKET_PATH`, beside the client socket OFA dials.
pub(super) fn api(target: &ConnectTarget) -> PathBuf {
    let client = target.socket_path().expect("a local socket");
    let stem = client
        .file_stem()
        .and_then(|stem| stem.to_str())
        .and_then(|stem| stem.strip_suffix("-client"))
        .expect("a client socket");
    client.with_file_name(format!("{stem}.sock"))
}

pub(super) fn seen<'a>(
    target: &'a ConnectTarget,
    boot: &'a str,
    panes: &[&'a str],
) -> Endpoint<'a> {
    Endpoint {
        target,
        verified: true,
        view: Some(View {
            boot,
            panes: panes.to_vec(),
        }),
    }
}

#[test]
fn a_pane_maps_to_its_daemon_by_the_socket_beside_it() {
    let (default, alpha) = (session("default"), session("alpha"));
    let sets = PaneSets::gather([
        seen(&default, "b1", &["w1:p1"]),
        seen(&alpha, "b2", &["w9:p1"]),
    ]);
    let first = sets.daemon(&api(&default)).expect("default is known");
    assert!(first.is_open("w1:p1"));
    assert!(!first.is_open("w9:p1"));
    let second = sets.daemon(&api(&alpha)).expect("alpha is known");
    assert!(second.is_open("w9:p1"));
    assert!(!second.is_open("w1:p1"));
}

#[test]
fn the_local_target_counts() {
    // Its socket follows this process's environment, so only what does not
    // depend on the socket's name is checked.
    let local = ConnectTarget::Local;
    let sets = PaneSets::gather([seen(&local, "b1", &["w1:p1"])]);
    assert!(sets.any_open("w1:p1"));
}

#[test]
fn a_socket_no_window_dials_is_unknown() {
    let alpha = session("alpha");
    let sets = PaneSets::gather([seen(&alpha, "b1", &["w1:p1"])]);
    let client = alpha.socket_path().expect("a local socket");
    for socket in [
        PathBuf::new(),
        PathBuf::from("/tmp/elsewhere/herdr.sock"),
        api(&session("beta")),
        // The client socket is not the API socket a pane names.
        client,
    ] {
        assert!(sets.daemon(&socket).is_none(), "{socket:?}");
    }
}

#[test]
fn a_daemon_with_no_panes_is_known_not_absent() {
    let alpha = session("alpha");
    let sets = PaneSets::gather([seen(&alpha, "b1", &[])]);
    let daemon = sets.daemon(&api(&alpha)).expect("known");
    assert!(!daemon.is_open("w1:p1"));
}

#[test]
fn an_unverified_or_blank_endpoint_is_left_out() {
    let alpha = session("alpha");
    let mut unverified = seen(&alpha, "b1", &["w1:p1"]);
    unverified.verified = false;
    let blank = Endpoint {
        target: &alpha,
        verified: true,
        view: None,
    };
    for endpoint in [unverified, blank] {
        assert!(PaneSets::gather([endpoint]).daemon(&api(&alpha)).is_none());
    }
}

#[test]
fn only_this_machines_sessions_count() {
    let alpha = session("alpha");
    let socket = ConnectTarget::Socket(alpha.socket_path().expect("a local socket"));
    let ssh = ConnectTarget::Ssh {
        target: "box".to_owned(),
        session: "alpha".to_owned(),
    };
    let sets = PaneSets::gather([
        seen(&socket, "b1", &["w1:p1"]),
        seen(&ssh, "b1", &["w1:p1"]),
    ]);
    assert!(sets.daemon(&api(&alpha)).is_none());
    assert!(!sets.any_open("w1:p1"));
}

#[test]
fn two_windows_on_one_daemon_add_up() {
    let alpha = session("alpha");
    let sets = PaneSets::gather([
        seen(&alpha, "b1", &["w1:p1"]),
        seen(&alpha, "b1", &["w1:p2"]),
    ]);
    let daemon = sets.daemon(&api(&alpha)).expect("known");
    assert!(daemon.is_open("w1:p1") && daemon.is_open("w1:p2"));
}

#[test]
fn two_boots_of_one_daemon_make_it_unknown() {
    let alpha = session("alpha");
    for order in [["b1", "b2"], ["b2", "b1"]] {
        let sets = PaneSets::gather([
            seen(&alpha, order[0], &["w1:p1"]),
            seen(&alpha, order[1], &["w1:p1"]),
        ]);
        assert!(sets.daemon(&api(&alpha)).is_none());
        assert!(sets.any_open("w1:p1"), "a pane id still protects");
    }
}

#[test]
fn the_daemon_key_names_its_socket_and_boot() {
    let alpha = session("alpha");
    let sets = PaneSets::gather([seen(&alpha, "b1", &[])]);
    let other = PaneSets::gather([seen(&alpha, "b2", &[])]);
    let key = |sets: &PaneSets| sets.daemon(&api(&alpha)).map(|daemon| daemon.key());
    assert_eq!(key(&sets), key(&sets));
    assert_ne!(key(&sets), key(&other));
    assert!(Path::new(&key(&sets).expect("known").client) == alpha.socket_path().expect("socket"));
}

#[test]
fn a_view_takes_every_pane_of_a_snapshot() {
    let mut snapshot = crate::sidebar::layout_tests::snapshot(7);
    for (index, workspace) in [(1, 0), (2, 3)] {
        let workspace_id = snapshot.workspaces[workspace].workspace_id.clone();
        snapshot
            .panes
            .push(herdr_client::protocol::ClientShellPane {
                pane_id: format!("{workspace_id}:p{index}"),
                tab_id: format!("{workspace_id}:t{index}"),
                workspace_id,
                label: None,
                cwd: None,
                foreground_cwd: None,
                focused: false,
                right_click_passthrough: false,
            });
    }
    let view = View::of(&snapshot);
    assert_eq!(view.boot, snapshot.boot_id);
    let ids: Vec<&str> = snapshot
        .panes
        .iter()
        .map(|pane| pane.pane_id.as_str())
        .collect();
    assert!(!ids.is_empty());
    assert_eq!(view.panes, ids);
}
