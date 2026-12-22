//! What the worker reads off a window's connections: each under the place
//! it really connects to, or not at all.
use super::*;
use crate::state::{ConnectionStatus, LiveState};
use crate::tasks::watch::Observed;
use crate::tasks::worker::record;
use std::ffi::OsString;

/// A connected live state whose snapshot runs Claude agents in `p0` and `p1`.
fn connected() -> LiveState {
    let mut live = LiveState::default();
    live.snapshot = Some(Arc::new(crate::sidebar::layout_tests::snapshot(2)));
    live.status = ConnectionStatus::Connected;
    live
}

fn no_env(_: &str) -> Option<OsString> {
    None
}

/// What one window with `endpoints` (the first selected, its state
/// `selected`) shows, under `var`.
fn window(
    endpoints: &[(ConnectTarget, LiveState)],
    selected: &LiveState,
    var: impl Fn(&str) -> Option<OsString>,
) -> Observed {
    let mut observed = Observed::default();
    record(
        &mut observed,
        endpoints.iter().map(|(target, live)| (target, live)),
        0,
        selected,
        &var,
    );
    observed
}

/// What an observation of only `host` and `session` with the fixture's
/// agents looks like.
fn only(host: Option<&str>, session: Option<&str>) -> Observed {
    let snapshot = crate::sidebar::layout_tests::snapshot(2);
    let mut observed = Observed::default();
    observed.connected(
        host,
        session,
        snapshot.agents.iter().map(|agent| {
            (
                agent.pane_id.clone(),
                Some(AgentKind::Claude),
                agent.agent_status,
            )
        }),
    );
    observed
}

#[test]
fn each_target_is_keyed_by_where_it_connects() {
    let ssh = ConnectTarget::Ssh {
        target: "build-box".into(),
        session: "default".into(),
    };
    let named = ConnectTarget::Session {
        name: "work".into(),
        development: false,
    };
    for (target, host, session) in [
        (ConnectTarget::Local, None, None),
        (ssh, Some("build-box"), Some("default")),
        (named, None, Some("work")),
    ] {
        let observed = window(&[(target.clone(), connected())], &connected(), no_env);
        assert_eq!(observed, only(host, session), "{target:?}");
    }
}

#[test]
fn a_local_target_follows_the_session_the_environment_names() {
    let observed = window(
        &[(ConnectTarget::Local, connected())],
        &connected(),
        |name: &str| (name == "HERDR_SESSION").then(|| OsString::from("work")),
    );
    assert_eq!(observed, only(None, Some("work")));
    let default = window(
        &[(ConnectTarget::Local, connected())],
        &connected(),
        |name: &str| (name == "HERDR_SESSION").then(|| OsString::from("default")),
    );
    assert_eq!(default, only(None, None), "either spelling");
}

#[test]
fn a_local_target_on_an_overridden_socket_is_left_out() {
    for var in ["HERDR_SOCKET_PATH", "HERDR_CLIENT_SOCKET_PATH"] {
        let observed = window(
            &[(ConnectTarget::Local, connected())],
            &connected(),
            |name: &str| (name == var).then(|| OsString::from("/tmp/elsewhere.sock")),
        );
        assert_eq!(observed, Observed::default(), "{var}");
    }
}

#[test]
fn development_sessions_and_sockets_are_left_out() {
    for target in [
        ConnectTarget::Session {
            name: "dev".into(),
            development: true,
        },
        ConnectTarget::Socket("/tmp/herdr.sock".into()),
    ] {
        let observed = window(&[(target.clone(), connected())], &connected(), no_env);
        assert_eq!(observed, Observed::default(), "{target:?}");
    }
}

#[test]
fn the_selected_endpoint_reads_the_windows_live_state_and_others_their_own() {
    let ssh = ConnectTarget::Ssh {
        target: "build-box".into(),
        session: "default".into(),
    };
    // The selected endpoint's own copy is stale; the window's is current.
    let stale = LiveState::default();
    let observed = window(
        &[(ConnectTarget::Local, stale), (ssh.clone(), connected())],
        &connected(),
        no_env,
    );
    let mut both = only(None, None);
    both.connected(
        Some("build-box"),
        Some("default"),
        crate::sidebar::layout_tests::snapshot(2)
            .agents
            .iter()
            .map(|agent| {
                (
                    agent.pane_id.clone(),
                    Some(AgentKind::Claude),
                    agent.agent_status,
                )
            }),
    );
    assert_eq!(observed, both);
    // A disconnected endpoint shows nothing, however recent its snapshot.
    let mut disconnected = connected();
    disconnected.status = ConnectionStatus::Connecting;
    let observed = window(
        &[(ConnectTarget::Local, connected()), (ssh, disconnected)],
        &connected(),
        no_env,
    );
    assert_eq!(observed, only(None, None));
}
