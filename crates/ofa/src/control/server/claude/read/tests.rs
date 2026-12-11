#![allow(clippy::unwrap_used)]
use super::*;
use crate::claude_session::{
    activity::Activity,
    connectors::{Configured, Connector, Scope, Transport},
    context::{Head, Tail, Turn, Usage},
    locate::ConfigDir,
};
use std::path::Path;
use std::path::PathBuf;

fn gathered(ambiguous: bool) -> Gathered {
    let turn = Turn {
        model: "claude-opus-5-5".into(),
        usage: Usage {
            cache_creation: 0,
            cache_read: 0,
            input: 1_000,
            output: 1,
        },
    };
    Gathered {
        activity: Activity::default(),
        configured: Configured {
            connectors: vec![Connector {
                name: "repo-server".into(),
                scope: Scope::Project,
                status: None,
                transport: Transport::Stdio,
            }],
            notes: Vec::new(),
        },
        fallback: false,
        head: Head {
            first: Some(turn.clone()),
            ..Head::default()
        },
        located: Located {
            ambiguous,
            config: ConfigDir {
                dir: PathBuf::from("/home/u/.claude"),
                origin: ConfigOrigin::Default,
            },
            transcript: PathBuf::from("/home/u/.claude/projects/p/s.jsonl"),
        },
        memory: (10, 2),
        repo: None,
        session_key: None,
        skills: (5, 1),
        tail: Tail {
            last: Some(turn),
            ..Tail::default()
        },
    }
}

#[test]
fn an_ambiguous_session_has_an_unknown_profile_and_project_connectors_only() {
    let status = report("w1:p1", &gathered(true)).unwrap();
    assert_eq!(status.profile, Profile::Unknown);
    assert!(
        status
            .connectors
            .iter()
            .all(|row| row.scope == Scope::Project)
    );
    assert!(
        status
            .notes
            .iter()
            .any(|note| note.contains("Profile unknown"))
    );
    assert_eq!((status.memory_files, status.skills), (2, 1));
}

#[test]
fn a_settled_session_names_its_profile_and_adds_no_note() {
    let status = report("w1:p1", &gathered(false)).unwrap();
    assert_eq!(status.profile, Profile::Default);
    assert!(status.notes.is_empty());
}

#[test]
fn the_foreground_folder_wins_over_the_panes_own() {
    let both = serde_json::json!({ "cwd": "/a", "foreground_cwd": "/b" });
    assert_eq!(pane_cwd(&both), Some("/b"));
    let own = serde_json::json!({ "cwd": "/a" });
    assert_eq!(pane_cwd(&own), Some("/a"));
    assert_eq!(pane_cwd(&serde_json::json!({})), None);
}

#[test]
fn a_launch_record_counts_only_for_its_own_boot() {
    let socket = PathBuf::from("/tmp/ofa-test-launch-boot/herdr-client.sock");
    launches::observe_boot(socket.clone(), "boot-1");
    launches::record(
        socket.clone(),
        "w1:p1".into(),
        "t1".into(),
        "/cfg/work".into(),
    );
    let pane = serde_json::json!({ "terminal_id": "t1" });
    let same = launch_of(&pane, &socket, Some("boot-1"), "w1:p1");
    assert_eq!(same.as_deref(), Some(Path::new("/cfg/work")));
    assert_eq!(launch_of(&pane, &socket, Some("boot-2"), "w1:p1"), None);
    assert_eq!(launch_of(&pane, &socket, None, "w1:p1"), None);
    let other = serde_json::json!({ "terminal_id": "t2" });
    assert_eq!(launch_of(&other, &socket, Some("boot-1"), "w1:p1"), None);
    launches::forget(&socket);
}
