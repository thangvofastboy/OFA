#![allow(clippy::unwrap_used)]
use super::*;
use crate::cli::{LaunchMode, LaunchOptions};

fn class(words: &str) -> Class {
    let words: Vec<&str> = words.split_whitespace().collect();
    match LaunchOptions::parse(words.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => classify(&invocation.command),
        mode => panic!("{words:?} parsed as {mode:?}"),
    }
}

#[test]
fn every_family_has_a_class_and_reads_stay_reads() {
    for words in [
        "status",
        "window list",
        "tab list",
        "pr status",
        "usage",
        "cleanup status",
        "task list",
        "config get theme",
        "events",
    ] {
        assert_eq!(class(words), Read, "{words}");
    }
}

#[test]
fn the_remote_family_and_local_commands_are_refused() {
    for words in ["remote status", "remote pair-code", "remote peers"] {
        assert_eq!(class(words), Refused(Reason::RemoteFamily), "{words}");
    }
    for words in ["mcp serve", "skill", "browser skill"] {
        assert_eq!(class(words), Refused(Reason::Local), "{words}");
    }
}

#[test]
fn starting_agents_or_commands_is_terminal() {
    for words in [
        "routine run nightly",
        "gate run checks --run r1",
        "task start build-it",
        "message send --to 3 hello",
    ] {
        assert_eq!(class(words), Terminal, "{words}");
    }
}

#[test]
fn destructive_and_outward_commands_never_just_run() {
    assert_eq!(class("app quit"), RemoteConfirm(Action::Quit));
    assert_eq!(class("window detach"), RemoteConfirm(Action::Detach));
    assert_eq!(class("pr merge"), ComputerConfirm);
    assert_eq!(class("ports forward 3000"), ComputerConfirm);
    assert_eq!(class("tab close 4"), Refused(Reason::UseTypedRoute));
    assert_eq!(class("task cancel 4"), Refused(Reason::UseTypedRoute));
    assert_eq!(
        class("config set remote.enabled true"),
        Refused(Reason::Credentials)
    );
    assert_eq!(class("autostart enable"), Refused(Reason::Credentials));
    assert_eq!(
        class("diagnostics bundle /tmp/x.zip"),
        Refused(Reason::WritesPath)
    );
}

#[test]
fn caller_pane_follow_and_implicit_cwd_commands_are_refused() {
    assert_eq!(class("processes"), Refused(Reason::NeedsPane));
    assert_eq!(class("processes --pane 2"), Read);
    assert_eq!(class("processes kill 42"), Refused(Reason::NeedsPane));
    assert_eq!(
        class("processes kill 42 --pane p1"),
        RemoteConfirm(Action::KillProcess {
            pane: "p1".into(),
            pid: 42,
        })
    );
    assert_eq!(class("events --follow"), Refused(Reason::Follows));
    assert_eq!(class("search file foo"), Refused(Reason::NeedsRepo));
    assert_eq!(class("lessons list"), Refused(Reason::NeedsRepo));
    assert_eq!(class("lessons list --repo /src/app"), Read);
    assert_eq!(
        class("docs section ../../etc/passwd x --repo /src/app"),
        Refused(Reason::OutsideRepo)
    );
    assert_eq!(
        class("docs section /etc/passwd x --repo /src/app"),
        Refused(Reason::OutsideRepo)
    );
}

#[test]
fn run_agrees_with_the_phone_table() {
    assert_eq!(class("run back"), Act);
    assert!(crate::remote::desk_allows("back"));
    assert_eq!(class("run no_such_command"), Refused(Reason::NotAllowed));
}

#[test]
fn refusal_codes_are_unique() {
    let reasons = [
        Reason::CallerPane,
        Reason::Credentials,
        Reason::Follows,
        Reason::Local,
        Reason::NeedsPane,
        Reason::NeedsRepo,
        Reason::NotAllowed,
        Reason::OutsideRepo,
        Reason::RemoteFamily,
        Reason::UseTypedRoute,
        Reason::WritesPath,
    ];
    let codes: std::collections::BTreeSet<_> = reasons.iter().map(|reason| reason.code()).collect();
    assert_eq!(codes.len(), reasons.len());
}

#[test]
fn a_relayed_note_names_its_workspace() {
    assert_eq!(class("notes"), Read);
    assert_eq!(class("notes get --workspace w_1"), Read);
    for words in [
        "notes set --workspace w_1 ship it",
        "notes clear --workspace w_1",
    ] {
        assert_eq!(class(words), Act, "{words}");
    }
    for words in ["notes get", "notes set ship it", "notes clear"] {
        assert_eq!(class(words), Refused(Reason::CallerPane), "{words}");
    }
}

fn parsed(words: &[&str]) -> C {
    match LaunchOptions::parse(words.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => invocation.command,
        mode => panic!("{words:?} parsed as {mode:?}"),
    }
}

#[test]
fn orchestrator_family_classes_and_repo_checks() {
    for words in [
        "timeline r1",
        "cost",
        "gate status --run r1",
        "budget",
        "digest",
        "company list",
        "company show",
        "company templates",
        "org list",
        "persona list",
        "persona show reviewer",
        "routine list",
        "message log",
        "orchestrator items --repo /src/app",
    ] {
        assert_eq!(class(words), Read, "{words}");
    }
    for words in [
        "orchestrator open",
        "company use acme",
        "company init starter",
        "message revoke",
        "review verdict approve --run r1 --repo /src/app",
    ] {
        assert_eq!(class(words), Act, "{words}");
    }
    assert_eq!(
        class("orchestrator items"),
        Refused(Reason::NeedsRepo),
        "orchestrator items requires --repo"
    );
    assert_eq!(
        class("review verdict approve --run r1"),
        Refused(Reason::NeedsRepo),
        "review verdict requires --repo"
    );
    for words in [
        &["retry", "r1"][..],
        &["fan-out", "--agent", "claude:2", "check"][..],
        &["company", "generate", "desc"][..],
        &["routine", "run", "nightly"][..],
        &["gate", "run", "checks", "--run", "r1"][..],
        &["message", "send", "--to", "3", "hi"][..],
    ] {
        assert_eq!(classify(&parsed(words)), Terminal, "{words:?}");
    }
    for words in [
        &["gate", "status", "--run", "r1", "--repo", "/src/app"][..],
        &["orchestrator", "items", "--repo", "/src/app"][..],
        &["timeline", "r1", "--repo", "/src/app"][..],
        &["cost", "--repo", "/src/app"][..],
        &["retry", "r1", "--repo", "/src/app"][..],
        &[
            "review",
            "verdict",
            "approve",
            "--run",
            "r1",
            "--repo",
            "/src/app",
        ][..],
    ] {
        assert_eq!(
            repo_of(&parsed(words)),
            Some(std::path::Path::new("/src/app")),
            "{words:?}"
        );
    }
}

#[test]
fn close_window_workspace_worktree_remove_and_task_tidy_are_remote_confirm() {
    assert_eq!(
        class("window close"),
        RemoteConfirm(Action::CloseWindow { id: None })
    );
    assert_eq!(
        class("window close 7"),
        RemoteConfirm(Action::CloseWindow { id: Some(7) })
    );
    assert_eq!(
        class("workspace close ws-1"),
        RemoteConfirm(Action::CloseWorkspace { id: "ws-1".into() })
    );
    assert_eq!(
        class("worktree remove ws-wt"),
        RemoteConfirm(Action::RemoveWorktree { id: "ws-wt".into() })
    );
    assert_eq!(
        class("task tidy 5"),
        RemoteConfirm(Action::TaskTidy { id: 5 })
    );
}
