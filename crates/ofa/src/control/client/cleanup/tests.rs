#![allow(clippy::unwrap_used)]
use super::*;
use crate::cleanup::{
    CacheSize, Docker, DockerItems, FailureKind, ItemKind, ItemRef, Kept, Overview, Phase,
    RemovalStage, Removed, Report, Size, Step, Unavailable, WorktreeState, fixtures,
};
use crate::merged_cleanup::Skip;
use std::path::PathBuf;

mod auto;
mod device;
mod junk;
mod kinds;
mod running;
mod system_notes;

fn report(found: &Report, removed: Option<Removed>) -> State {
    State::Report {
        last_removal: removed.map(Box::new),
        report: Box::new(Overview::new(found, &[])),
    }
}

fn empty() -> Report {
    Report {
        caches: Default::default(),
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    }
}

fn something() -> Report {
    let mut found = empty();
    found.docker = Docker::Local {
        host: "unix:///var/run/docker.sock".into(),
        items: DockerItems {
            images: vec![fixtures::Image {
                id: "sha256:aaa".into(),
                size: Some(1 << 20),
            }],
            ..DockerItems::default()
        },
    };
    found.worktrees.workspaces = vec![
        fixtures::Worktree {
            focused: false,
            label: "done".into(),
            number: Some(9),
            path: Some(PathBuf::from("/w/done")),
            size: Some(CacheSize::Exact(2 << 20)),
            state: WorktreeState::Removable,
            workspace: "w1".into(),
        },
        fixtures::Worktree {
            focused: false,
            label: "wip".into(),
            number: None,
            path: None,
            size: None,
            state: WorktreeState::Kept(Kept::Skip(Skip::Dirty)),
            workspace: "w2".into(),
        },
    ];
    found
}

/// What a state prints and how it exits.
fn run(state: &State) -> (String, u8, serde_json::Value) {
    let output = status(state).unwrap();
    (output.text, output.status, output.json)
}

#[test]
fn no_report_yet_exits_with_nothing_and_a_failure_exits_refused() {
    let step = Step {
        done: 1,
        phase: Phase::Docker,
        total: 3,
    };
    for state in [
        State::Closed,
        State::Scanning { step: None },
        State::Scanning { step: Some(step) },
        State::Removing {
            command: None,
            current: Some(ItemRef {
                kind: ItemKind::Cache,
                name: "/w/app/target".into(),
            }),
            done: 1,
            stage: RemovalStage::Items,
            total: 4,
        },
    ] {
        let (text, code, json) = run(&state);
        assert_eq!(code, exit::NOTHING, "{state:?}");
        assert!(!text.is_empty());
        assert_eq!(json, serde_json::to_value(&state).unwrap());
    }
    let failed = State::Failed {
        message: Some("git could not list".into()),
        reason: FailureKind::ScanFailed,
    };
    let (text, code, json) = run(&failed);
    assert_eq!(code, exit::REFUSED);
    assert!(
        text.contains("the scan failed: git could not list"),
        "{text}"
    );
    assert_eq!(json["reason"], "scan_failed");
}

#[test]
fn a_report_exits_done_even_with_nothing_to_clean() {
    let (text, code, json) = run(&report(&empty(), None));
    assert_eq!(code, 0);
    assert!(text.starts_with("Nothing to clean up."), "{text}");
    assert_eq!(json["report"]["nothing_to_clean"], true);

    let (text, code, json) = run(&report(&something(), None));
    assert_eq!(code, 0);
    assert_eq!(json["report"]["nothing_to_clean"], false);
    assert!(!text.contains("Nothing to clean up."));
}

#[test]
fn the_text_says_what_is_kept_and_what_is_found() {
    let removed = Removed {
        at_least: false,
        freed: Size {
            bytes: 3 << 20,
            exact: false,
        },
        pending: 1,
        report: None,
        skipped: 2,
        up_to: false,
    };
    let (text, ..) = run(&report(&something(), Some(removed)));
    assert!(text.contains("Worktrees: 2 found, 2.0 MiB"), "{text}");
    assert!(
        text.contains("done #9 (removable, 2.0 MiB) /w/done"),
        "{text}"
    );
    assert!(
        text.contains("wip (kept, has uncommitted or untracked files)"),
        "{text}"
    );
    assert!(
        text.contains("Docker on this machine (unix:///var/run/docker.sock): 1 found, 1.0 MiB"),
        "{text}"
    );
    assert!(text.contains("image sha256:aaa (1.0 MiB)"), "{text}");
    assert!(
        text.contains(
            "Last removal freed \u{2265} 3.0 MiB; 2 left alone, 1 still waiting for Herdr"
        ),
        "{text}"
    );
}

#[test]
fn a_cut_group_says_how_many_lines_it_left_out() {
    let mut found = empty();
    found.caches.found = (0..60)
        .map(|n| fixtures::Cache {
            busy: false,
            kind: crate::cleanup::Kind::Cargo,
            outside_repo: false,
            path: PathBuf::from(format!("/w/{n}/target")),
            root: PathBuf::from(format!("/w/{n}")),
            size: CacheSize::Exact(1),
            walked: false,
        })
        .collect();
    let (text, _, json) = run(&report(&found, None));
    assert!(text.contains("Build caches: 60 found"), "{text}");
    assert!(text.contains("... and 10 more"), "{text}");
    assert_eq!(json["report"]["caches"]["truncated"], true);
}

#[test]
fn open_says_whether_it_opened_the_drawer() {
    let output = opened(false).unwrap();
    assert_eq!(output.status, 0);
    assert_eq!(
        output.json,
        serde_json::json!({"already_open": false, "opened": true})
    );
    let output = opened(true).unwrap();
    assert_eq!(output.status, 0);
    assert_eq!(
        output.json,
        serde_json::json!({"already_open": true, "opened": false})
    );
    assert!(output.text.contains("left as it is"));
}

#[test]
fn refusals_map_to_the_shared_exit_codes() {
    use crate::control::ErrorCode;
    let rejected = |code| crate::Error::ControlRejected {
        code,
        message: String::new(),
    };
    // A session that is not this machine's: refused. Another session's
    // window, or none: not found. A dialog in the window: busy.
    assert_eq!(
        super::super::status(&rejected(ErrorCode::Failed)),
        exit::REFUSED
    );
    assert_eq!(
        super::super::status(&rejected(ErrorCode::WorkspaceNotFound)),
        exit::NOT_FOUND
    );
    assert_eq!(
        super::super::status(&rejected(ErrorCode::NotFound)),
        exit::NOT_FOUND
    );
    assert_eq!(
        super::super::status(&rejected(ErrorCode::WindowBusy)),
        exit::BUSY
    );
}
