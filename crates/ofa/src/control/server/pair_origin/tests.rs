use super::*;
use crate::{
    control::protocol::{
        Response,
        relay::Via,
        settings::{PairCode, Reply},
    },
    remote::{Listener, Store},
};
use std::{collections::HashMap, net::IpAddr};

const APP: u32 = 900;
/// Every process in the tables started at this unix second.
const STARTED: u64 = 100;
/// The caller as the kernel recorded it at accept: pid 50, uid 1000.
const CALLER: Connected = Connected {
    accepted: 200,
    pid: 50,
    uid: 1000,
};

/// A process table from `(pid, parent, uid, name)` rows, as `/proc` would
/// give, without reading it.
fn table(rows: &[(u32, u32, u32, &str)]) -> impl Fn(u32) -> Option<Process> {
    let rows: HashMap<u32, Process> = rows
        .iter()
        .map(|&(pid, parent, uid, name)| {
            (
                pid,
                Process {
                    name: name.to_owned(),
                    parent: (parent != 0).then_some(parent),
                    started: STARTED,
                    uid: Some(uid),
                },
            )
        })
        .collect();
    move |pid| rows.get(&pid).cloned()
}

#[test]
fn a_shell_reached_over_ssh_is_issued_a_code() {
    // OpenSSH 9.8+: a root monitor `sshd-session` and the user's child.
    let session = table(&[
        (50, 40, 1000, "ofa"),
        (40, 31, 1000, "bash"),
        (31, 30, 1000, "sshd-session"),
        (30, 2, 0, "sshd-session"),
        (2, 1, 0, "sshd"),
        (1, 0, 0, "systemd"),
    ]);
    assert_eq!(judge(CALLER, APP, session), Ok(()));
    let classic = table(&[
        (50, 40, 1000, "ofa"),
        (40, 30, 1000, "zsh"),
        (30, 2, 0, "sshd"),
        (2, 1, 0, "sshd"),
        (1, 0, 0, "systemd"),
    ]);
    assert_eq!(judge(CALLER, APP, classic), Ok(()));
}

#[test]
fn a_pane_of_herdr_is_refused_even_with_sshd_above_it() {
    let pane = table(&[
        (50, 40, 1000, "ofa"),
        (40, 35, 1000, "zsh"),
        (35, 30, 1000, "herdr"),
        (30, 2, 0, "sshd"),
        (2, 1, 0, "sshd"),
        (1, 0, 0, "systemd"),
    ]);
    assert_eq!(judge(CALLER, APP, pane), Err(Refusal::Pane));
}

#[test]
fn this_app_in_the_chain_is_refused() {
    let child = table(&[
        (50, APP, 1000, "ofa"),
        (APP, 30, 1000, "ofa"),
        (30, 2, 0, "sshd"),
        (2, 1, 0, "sshd"),
        (1, 0, 0, "systemd"),
    ]);
    assert_eq!(judge(CALLER, APP, child), Err(Refusal::ThisApp));
}

#[test]
fn a_chain_without_a_root_sshd_is_refused() {
    let desktop = table(&[
        (50, 40, 1000, "ofa"),
        (40, 1, 1000, "gnome-terminal"),
        (1, 0, 0, "systemd"),
    ]);
    assert_eq!(judge(CALLER, APP, desktop), Err(Refusal::NoSsh));
    // A process named sshd that the user owns proves nothing.
    let fake = table(&[
        (50, 40, 1000, "ofa"),
        (40, 1, 1000, "sshd"),
        (1, 0, 0, "systemd"),
    ]);
    assert_eq!(judge(CALLER, APP, fake), Err(Refusal::NoSsh));
    // An unknown caller, or an owner sysinfo could not read, is refused.
    assert_eq!(
        judge(Connected { pid: 77, ..CALLER }, APP, table(&[])),
        Err(Refusal::NoSsh)
    );
    let unknown = |pid| match pid {
        50 => Some(Process {
            name: "ofa".to_owned(),
            parent: Some(40),
            started: STARTED,
            uid: Some(1000),
        }),
        40 => Some(Process {
            name: "sshd".to_owned(),
            parent: None,
            started: STARTED,
            uid: None,
        }),
        _ => None,
    };
    assert_eq!(judge(CALLER, APP, unknown), Err(Refusal::NoSsh));
    // Nor is a caller whose own owner cannot be read.
    let unowned = |pid| {
        (pid == 50).then(|| Process {
            name: "ofa".to_owned(),
            parent: None,
            started: STARTED,
            uid: None,
        })
    };
    assert_eq!(judge(CALLER, APP, unowned), Err(Refusal::Replaced));
}

#[test]
fn a_looping_or_endless_chain_is_refused_within_its_bound() {
    let looping = table(&[(50, 40, 1000, "ofa"), (40, 50, 1000, "bash")]);
    assert_eq!(judge(CALLER, APP, looping), Err(Refusal::NoSsh));
    let endless = |pid: u32| {
        Some(Process {
            name: "bash".to_owned(),
            parent: Some(pid + 1),
            started: STARTED,
            uid: Some(1000),
        })
    };
    assert_eq!(judge(CALLER, APP, endless), Err(Refusal::NoSsh));
}

#[test]
fn an_mcp_relay_is_refused() {
    let mcp = Via::Mcp {
        client: Some("client".into()),
    };
    assert_eq!(precheck(Some(&mcp), true, Some(CALLER)), Err(Refusal::Mcp));
}

#[test]
fn the_code_never_shows_in_debug_output() {
    let code = PairCode {
        digits: "482916".into(),
        expires_in: 120,
    };
    let response = Response::Settings {
        reply: Reply::PairCode { code: code.clone() },
    };
    for text in [format!("{code:?}"), format!("{response:?}")] {
        assert!(!text.contains("482916"), "{text}");
    }
    // The answer itself carries it: the CLI prints it to that terminal only.
    assert!(serde_json::to_string(&response).unwrap().contains("482916"));
}

fn over_ssh() -> impl Fn(u32) -> Option<Process> {
    table(&[
        (50, 40, 1000, "ofa"),
        (40, 30, 1000, "zsh"),
        (30, 2, 0, "sshd"),
        (2, 1, 0, "sshd"),
        (1, 0, 0, "systemd"),
    ])
}

#[test]
fn a_process_that_took_the_callers_pid_after_it_connected_is_refused() {
    let later = Connected {
        accepted: STARTED - 5,
        ..CALLER
    };
    assert_eq!(judge(later, APP, over_ssh()), Err(Refusal::Replaced));
    let other_user = Connected {
        uid: 1001,
        ..CALLER
    };
    assert_eq!(judge(other_user, APP, over_ssh()), Err(Refusal::Replaced));
    // Start times are whole seconds: one second of slack is not a refusal.
    let same_second = Connected {
        accepted: STARTED - 1,
        ..CALLER
    };
    assert_eq!(judge(same_second, APP, over_ssh()), Ok(()));
}

#[test]
fn a_pidfd_names_its_process_in_fdinfo() {
    let live = "pos:\t0\nflags:\t02000002\nmnt_id:\t15\nino:\t1063\nPid:\t4242\nNSpid:\t4242\n";
    assert_eq!(fdinfo_pid(live), Some(4242));
    assert_eq!(fdinfo_pid("Pid:\t-1\n"), Some(-1));
    assert_eq!(fdinfo_pid("pos:\t0\n"), None);
}

#[cfg(target_os = "linux")]
#[test]
fn a_connection_records_the_pid_uid_and_pidfd_of_the_process_at_the_other_end() {
    let (ours, _theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    let (connected, pidfd) = socket::connected(&ours);
    let connected = connected.unwrap();
    assert_eq!(connected.pid, std::process::id());
    assert_eq!(connected.uid, nix::unistd::getuid().as_raw());
    // Linux 6.5 and later: the pidfd still names this live process.
    if let Some(pidfd) = pidfd {
        assert!(still_same(&pidfd, connected.pid));
        assert!(!still_same(&pidfd, connected.pid + 1));
    }
}

#[test]
fn precheck_refuses_before_anything_is_read() {
    let mcp = Via::Mcp { client: None };
    assert_eq!(precheck(Some(&mcp), true, Some(CALLER)), Err(Refusal::Mcp));
    if cfg!(target_os = "linux") {
        assert_eq!(
            precheck(None, false, Some(CALLER)),
            Err(Refusal::NotServing)
        );
        assert_eq!(precheck(None, true, None), Err(Refusal::NoCaller));
        assert_eq!(precheck(None, true, Some(CALLER)), Ok(CALLER));
    } else {
        assert_eq!(
            precheck(None, true, Some(CALLER)),
            Err(Refusal::Unsupported)
        );
    }
}

#[test]
fn each_refusal_answers_with_its_code() {
    for (refusal, code) in [
        (Refusal::Mcp, ErrorCode::InvalidRequest),
        (Refusal::NoCaller, ErrorCode::InvalidRequest),
        (Refusal::NoSsh, ErrorCode::InvalidRequest),
        (Refusal::NotServing, ErrorCode::Unsupported),
        (Refusal::Pane, ErrorCode::InvalidRequest),
        (Refusal::Replaced, ErrorCode::InvalidRequest),
        (Refusal::ThisApp, ErrorCode::InvalidRequest),
        (Refusal::Unsupported, ErrorCode::Unsupported),
    ] {
        assert_eq!(refusal.code(), code, "{refusal:?}");
    }
}

#[test]
fn issuing_fills_only_the_ssh_slot() {
    let store = Store::open(None);
    let now = Instant::now();
    let reported: Option<IpAddr> = "192.0.2.7".parse().ok();
    let code = issue_code(&store, now, 1_700_000_000, reported).unwrap();
    assert_eq!(code.expires_in, 120);
    assert_eq!(store.code(now), None, "no screen code appears");
    // The phone listener does not take it; the peer listener does.
    assert!(
        store
            .redeem_on(&code.digits, "x", now, 1, Listener::Main)
            .is_err()
    );
    let (_, peer) = store
        .redeem_on(&code.digits, "x", now, 1, Listener::Peer)
        .unwrap();
    assert_eq!(
        (peer.code_issued, peer.reported_from),
        (Some(1_700_000_000), reported)
    );
}
