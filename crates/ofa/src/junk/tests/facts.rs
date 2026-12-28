use crate::junk::facts::{Env, Owner, Stat, Status, bounded_argv, env};
use crate::processes::Identity;
use std::{ffi::OsString, path::PathBuf};

fn environ(entries: &[&str]) -> Env {
    let entries: Vec<OsString> = entries.iter().map(OsString::from).collect();
    env(&entries)
}

/// A real stat line, with `comm` and the tty in place.
fn stat_line(comm: &str, tty: i64) -> String {
    format!(
        "6209 ({comm}) S 6056 6209 6056 {tty} 6209 4194560 39773043 4762379382 5208971 94 \
         110 21 3 2 20 0 41 0 81234567 1386049536 101957 18446744073709551615"
    )
}

#[test]
fn stat_reads_tty_and_start_ticks_after_the_last_parenthesis() {
    let stat = Stat::parse(&stat_line("claude", 34817));
    assert_eq!(stat.tty, Some(true));
    assert_eq!(stat.ticks, Some(81_234_567));
    let detached = Stat::parse(&stat_line("a (b) c", 0));
    assert_eq!(
        (detached.tty, detached.ticks),
        (Some(false), Some(81_234_567))
    );
    let spaced = Stat::parse(&stat_line("tmux: server", 0));
    assert_eq!((spaced.tty, spaced.ticks), (Some(false), Some(81_234_567)));
}

#[test]
fn a_stat_that_does_not_parse_is_unknown() {
    for stat in [
        String::new(),
        "6209 claude S 6056 6209 6056 34817".to_owned(),
        "6209 (claude) S 6056 6209 6056".to_owned(),
        "6209 (claude) S 6056 6209 6056 tty".to_owned(),
        "6209 (claude".to_owned(),
    ] {
        assert_eq!(Stat::parse(&stat).tty, None, "{stat:?}");
        assert_eq!(Stat::parse(&stat).ticks, None, "{stat:?}");
    }
    let bad_ticks = stat_line("x", 0).replace("81234567", "-5");
    assert_eq!(Stat::parse(&bad_ticks).ticks, None);
}

#[test]
fn status_reads_uids_and_an_ignored_hangup() {
    let status = "Name:\tvite\nUid:\t1000\t1001\t1000\t1000\nSigIgn:\t0000000000001001\n";
    assert_eq!(
        Status::parse(status),
        Status {
            euid: Some(1001),
            sighup_ignored: Some(true),
            uid: Some(1000),
        }
    );
    let caught = "Uid:\t1000\t1000\t1000\t1000\nSigIgn:\t0000000000001000\n";
    assert_eq!(Status::parse(caught).sighup_ignored, Some(false));
}

#[test]
fn a_status_line_that_is_missing_or_bad_is_unknown() {
    let empty = Status::parse("");
    assert_eq!(
        empty,
        Status {
            euid: None,
            sighup_ignored: None,
            uid: None,
        }
    );
    let bad = Status::parse("Uid:\t1000\nSigIgn:\tzz\n");
    assert_eq!((bad.uid, bad.euid, bad.sighup_ignored), (None, None, None));
    let negative = Status::parse("Uid:\t-1\t1000\t1000\t1000\n");
    assert_eq!((negative.uid, negative.euid), (None, None));
}

#[test]
fn env_keeps_only_the_three_keys() {
    let env = environ(&[
        "PATH=/usr/bin",
        "HERDR_PANE_ID=w2S:p1",
        "HERDR_SOCKET_PATH=/run/user/1000/herdr/herdr.sock",
        "OFA_TOOL_OWNER=4242:1766800000",
        "HERDR_TAB_ID=w2S:t1",
    ]);
    assert_eq!(env.pane_id.as_deref(), Some("w2S:p1"));
    assert_eq!(
        env.socket,
        Some(PathBuf::from("/run/user/1000/herdr/herdr.sock"))
    );
    assert_eq!(
        env.owner,
        Owner::By(Identity {
            pid: 4242,
            started: 1_766_800_000,
        })
    );
}

#[test]
fn a_missing_or_empty_key_is_absent() {
    let env = environ(&["PATH=/usr/bin", "HERDR_PANE_ID=", "HERDR_SOCKET_PATH="]);
    assert_eq!(env.pane_id, None);
    assert_eq!(env.socket, None);
    assert_eq!(env.owner, Owner::Unmarked);
}

#[test]
fn a_duplicate_key_is_unknown() {
    let env = environ(&[
        "HERDR_PANE_ID=w1:p1",
        "HERDR_PANE_ID=w1:p2",
        "HERDR_SOCKET_PATH=/a/herdr.sock",
        "HERDR_SOCKET_PATH=/a/herdr.sock",
        "OFA_TOOL_OWNER=1:2",
        "OFA_TOOL_OWNER=1:2",
    ]);
    assert_eq!(env.pane_id, None);
    assert_eq!(env.socket, None);
    assert_eq!(env.owner, Owner::Unknown);
}

#[test]
fn an_oversized_value_is_unknown() {
    let pane = format!("HERDR_PANE_ID={}", "p".repeat(300));
    let socket = format!("HERDR_SOCKET_PATH=/{}", "s".repeat(5000));
    let env = environ(&[&pane, &socket]);
    assert_eq!(env.pane_id, None);
    assert_eq!(env.socket, None);
}

#[test]
fn a_bad_or_empty_mark_is_unknown_not_absent() {
    assert_eq!(environ(&["OFA_TOOL_OWNER=x"]).owner, Owner::Unknown);
    assert_eq!(environ(&["OFA_TOOL_OWNER="]).owner, Owner::Unknown);
    assert_eq!(environ(&["OFA_TOOL_OWNER"]).owner, Owner::Unmarked);
}

#[test]
fn a_key_that_only_starts_the_same_is_another_key() {
    let env = environ(&["HERDR_PANE_ID_OLD=w1:p1", "XHERDR_PANE_ID=w1:p2"]);
    assert_eq!(env.pane_id, None);
}

#[cfg(unix)]
#[test]
fn a_value_that_is_not_utf8_is_unknown() {
    use std::os::unix::ffi::OsStringExt as _;
    let entries = [
        OsString::from_vec(b"HERDR_PANE_ID=w1:\xffp1".to_vec()),
        OsString::from_vec(b"HERDR_SOCKET_PATH=/a/\xff/herdr.sock".to_vec()),
        OsString::from_vec(b"OFA_TOOL_OWNER=1:\xff".to_vec()),
        OsString::from_vec(b"\xff=1".to_vec()),
    ];
    let env = env(&entries);
    assert_eq!(env.pane_id, None);
    assert_eq!(env.socket, None);
    assert_eq!(env.owner, Owner::Unknown);
}

#[test]
fn argv_is_bounded() {
    let long = "a".repeat(2000);
    let many: Vec<OsString> = (0..100).map(|_| OsString::from(long.as_str())).collect();
    let argv = bounded_argv(&many);
    assert_eq!(argv.len(), 32);
    // Cut to 512 characters and marked as cut.
    assert!(
        argv.iter()
            .all(|arg| arg.chars().count() == 513 && arg.ends_with('…'))
    );
    let whole = bounded_argv(&[OsString::from("a".repeat(512))]);
    assert_eq!(
        whole[0].chars().count(),
        512,
        "an argument at the bound is whole"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn this_process_is_listed_with_its_own_facts() {
    let listed = crate::junk::facts::list().expect("listing");
    let me = crate::processes::marker::own().expect("own identity");
    let mine = listed
        .iter()
        .find(|facts| facts.identity == me)
        .expect("this process is listed");
    let uid = rustix::process::getuid().as_raw();
    assert_eq!((mine.uid, mine.euid), (Some(uid), Some(uid)));
    assert!(mine.tty.is_some());
    assert!(mine.ticks.is_some());
    assert!(mine.sighup_ignored.is_some());
    assert!(!mine.argv.is_empty());
    assert!(listed.iter().any(|facts| facts.identity.pid == 1));
}

#[test]
fn stat_reads_the_parent_pid() {
    assert_eq!(Stat::parse(&stat_line("claude", 0)).parent, Some(6056));
    let orphan = "1 (systemd) S 0 1 1 0 -1 4194560 0 0 0 0 0 0 0 0 20 0 1 0 5 1 1 1";
    assert_eq!(Stat::parse(orphan).parent, Some(0));
}

#[test]
fn a_stat_whose_parent_is_not_the_listings_is_unknown() {
    let stat = Stat::parse(&stat_line("vite", 0));
    assert_eq!(stat.of_listed(Some(6056)), stat);
    // The pid was reused between the listing and the read.
    for listed in [Some(1), None] {
        assert_eq!(stat.of_listed(listed), Stat::default(), "{listed:?}");
    }
    let orphan = Stat::parse("1 (systemd) S 0 1 1 0 -1 4194560 0 0 0 0 0 0 0 0 20 0 1 0 5 1 1 1");
    assert_eq!(orphan.of_listed(None), orphan);
    assert_eq!(Stat::default().of_listed(Some(6056)), Stat::default());
}
