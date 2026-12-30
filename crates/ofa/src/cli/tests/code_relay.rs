//! Relay classification and safety bounds for `code read/open/edit`,
//! `search --repo`, `scripts`, and `assist explain`.
use crate::{
    cli::{LaunchMode, LaunchOptions},
    control::{Class, Reason, classify, repo_of},
};
use std::path::Path;

fn parsed(words: &[&str]) -> crate::cli::control::ControlCommand {
    match LaunchOptions::parse(words.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => invocation.command,
        mode => panic!("{words:?} parsed as {mode:?}"),
    }
}

#[test]
fn code_search_scripts_and_explain_classify_correctly() {
    assert_eq!(
        classify(&parsed(&["search", "file", "foo"])),
        Class::Refused(Reason::NeedsRepo)
    );
    let search_repo = parsed(&["search", "file", "foo", "--repo", "/src/app"]);
    assert_eq!(classify(&search_repo), Class::Read);
    assert_eq!(repo_of(&search_repo), Some(Path::new("/src/app")));

    assert_eq!(
        classify(&parsed(&["code", "read", "src/main.rs"])),
        Class::Refused(Reason::NeedsRepo)
    );
    let read_ok = parsed(&["code", "read", "src/main.rs", "--repo", "/src/app"]);
    assert_eq!(classify(&read_ok), Class::Terminal);
    assert_eq!(repo_of(&read_ok), Some(Path::new("/src/app")));

    assert_eq!(
        classify(&parsed(&[
            "code",
            "read",
            "../secret",
            "--repo",
            "/src/app"
        ])),
        Class::Refused(Reason::OutsideRepo)
    );
    assert_eq!(
        classify(&parsed(&[
            "code",
            "read",
            "/etc/passwd",
            "--repo",
            "/src/app"
        ])),
        Class::Refused(Reason::OutsideRepo)
    );

    assert_eq!(
        classify(&parsed(&["code", "open", "foo.rs:10"])),
        Class::Act
    );
    assert_eq!(
        classify(&parsed(&["code", "edit", "foo.rs:10"])),
        Class::Terminal
    );
    assert_eq!(classify(&parsed(&["scripts"])), Class::Read);
    assert_eq!(classify(&parsed(&["scripts", "run"])), Class::Terminal);
    assert_eq!(classify(&parsed(&["assist", "explain"])), Class::Terminal);
}
