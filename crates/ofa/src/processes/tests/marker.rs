use super::*;
use crate::processes::marker::{KEY, mark, own, parse};
use std::{ffi::OsStr, process::Command};

fn me() -> Identity {
    own().expect("this process's own identity")
}

#[test]
fn parse_reads_back_what_mark_writes() {
    let mut command = Command::new("true");
    mark(&mut command);
    let (_, value) = command.get_envs().next().expect("one variable");
    assert_eq!(parse(value.expect("set, not removed")), Some(me()));
}

#[test]
fn parse_takes_a_pid_and_a_start_time() {
    assert_eq!(
        parse(OsStr::new("4242:1766800000")),
        Some(Identity {
            pid: 4242,
            started: 1_766_800_000,
        })
    );
}

#[test]
fn parse_refuses_anything_else() {
    let long = format!("{}1:1", "0".repeat(60));
    for value in [
        "",
        ":",
        "4242",
        "4242:",
        ":1766800000",
        "0:1766800000",
        "-1:1766800000",
        "+1:1766800000",
        " 1:1766800000",
        "1:1766800000 ",
        "1:2:3",
        "1;2",
        "x:1",
        "1:x",
        "4294967296:1",
        long.as_str(),
    ] {
        assert_eq!(parse(OsStr::new(value)), None, "{value:?}");
    }
}

#[cfg(unix)]
#[test]
fn parse_refuses_a_value_that_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt as _;
    assert_eq!(parse(OsStr::from_bytes(b"1:\xff")), None);
}

#[test]
fn mark_sets_only_the_one_key() {
    let mut command = Command::new("true");
    mark(&mut command);
    let envs: Vec<_> = command.get_envs().collect();
    let value = format!("{}:{}", me().pid, me().started);
    assert_eq!(envs, [(OsStr::new(KEY), Some(OsStr::new(&value)))]);
}

#[test]
fn mark_replaces_a_stale_value() {
    let mut command = Command::new("true");
    command.env(KEY, "1:2");
    mark(&mut command);
    let envs: Vec<_> = command.get_envs().collect();
    let value = format!("{}:{}", me().pid, me().started);
    assert_eq!(envs, [(OsStr::new(KEY), Some(OsStr::new(&value)))]);
}

#[test]
fn own_identity_is_the_one_a_listing_gives() {
    let mut system = System::new().expect("system");
    refresh(&mut system);
    let listed = system
        .process(Pid::from_u32(std::process::id()))
        .map(identity)
        .expect("this process is listed");
    assert_eq!(me(), listed);
}
