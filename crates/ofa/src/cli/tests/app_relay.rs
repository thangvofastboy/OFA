//! Relay classification for `update`, `logs`, `diagnostics`, `discord`, `db`,
//! `assist`, and `guard`.
use crate::{
    cli::{LaunchMode, LaunchOptions},
    control::{Class, Reason, classify},
};

fn class(words: &[&str]) -> Class {
    match LaunchOptions::parse(words.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => classify(&invocation.command),
        mode => panic!("{words:?} parsed as {mode:?}"),
    }
}

#[test]
fn updates_logs_diagnostics_and_misc_families_classify_correctly() {
    assert_eq!(class(&["update", "status"]), Class::Read);
    assert_eq!(class(&["update", "check"]), Class::Read);
    assert_eq!(class(&["update", "install"]), Class::ComputerConfirm);

    assert_eq!(class(&["logs"]), Class::Terminal);
    assert_eq!(class(&["logs", "--lines", "50"]), Class::Terminal);
    assert_eq!(
        class(&["logs", "--path"]),
        Class::Refused(Reason::Credentials)
    );
    assert_eq!(
        class(&["diagnostics", "bundle", "/tmp/x.txt"]),
        Class::Refused(Reason::WritesPath)
    );

    assert_eq!(class(&["discord", "status"]), Class::Read);
    assert_eq!(
        class(&["discord", "token"]),
        Class::Refused(Reason::Credentials)
    );
    assert_eq!(
        class(&["discord", "enable"]),
        Class::Refused(Reason::Credentials)
    );

    assert_eq!(class(&["db", "list"]), Class::Read);
    assert_eq!(class(&["db", "test", "main"]), Class::Act);

    assert_eq!(class(&["assist", "explain"]), Class::Terminal);
    assert_eq!(
        class(&["guard", "status", "--repo", "/src/app"]),
        Class::Read
    );
    assert_eq!(
        class(&["guard", "check-push", "--config", "/tmp/g.toml"]),
        Class::Refused(Reason::WritesPath)
    );
}
