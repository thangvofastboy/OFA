//! claude-swap profiles on the wire: `spawn` and `start` carry the asked
//! profile and a tree's allowed list, a spawn's reply its profile and
//! warning, and the version says the shapes changed.
use super::*;

#[test]
fn spawn_and_start_carry_a_profile_and_the_allowed_list() {
    let spawn = op(r#"{"op":"spawn","profile":"alt","prompt":"x"}"#);
    assert!(
        matches!(&spawn, TaskOp::Spawn { profile: Some(profile), .. } if profile == "alt"),
        "{spawn:?}"
    );
    assert_eq!(
        serde_json::to_string(&spawn).unwrap(),
        r#"{"op":"spawn","profile":"alt","prompt":"x"}"#
    );
    let start =
        op(r#"{"op":"start","goal":"g","profile":"auto","limits":{"allowed_profiles":[]}}"#);
    let TaskOp::Start(draft) = start else {
        panic!("{start:?}");
    };
    assert_eq!(draft.profile.as_deref(), Some("auto"));
    // An empty list is kept: it allows any enabled profile.
    assert_eq!(draft.limits.allowed_profiles, Some(Vec::new()));
    let text = serde_json::to_string(&TaskOp::Start(draft.clone())).unwrap();
    assert!(text.contains(r#""allowed_profiles":[]"#), "{text}");
    assert_eq!(
        serde_json::from_str::<TaskOp>(&text).unwrap(),
        TaskOp::Start(draft)
    );
}

#[test]
fn a_spawn_reply_carries_its_profile_and_warning() {
    let spawned = Response::Task {
        reply: Reply::Spawned(Box::new(Spawned {
            after: None,
            branch: None,
            id: 6,
            pane: None,
            profile: Some("alt".into()),
            reason: None,
            state: TaskState::Starting,
            warning: Some("ignored".into()),
        })),
    };
    let text = serde_json::to_string(&spawned).unwrap();
    assert!(text.contains(r#""profile":"alt""#), "{text}");
    assert!(text.contains(r#""warning":"ignored""#), "{text}");
    assert_eq!(serde_json::from_str::<Response>(&text).unwrap(), spawned);
}

#[test]
fn task_profiles_raise_the_protocol_version() {
    const { assert!(crate::control::protocol::PROTOCOL_VERSION >= 12) };
}
