//! `task_spawn` takes a claude-swap profile name, bounded as other names;
//! the app checks that claude-swap lists it.
use super::*;
use crate::cli::control::TaskCommand;

#[test]
fn task_spawn_takes_a_bounded_profile_name() {
    let built = build("task_spawn", json!({ "prompt": "x", "profile": "alt" })).unwrap();
    assert!(
        matches!(&built, ControlCommand::Task(TaskCommand::Spawn { profile: Some(profile), .. }) if profile == "alt"),
        "{built:?}"
    );
    assert!(matches!(
        build(
            "task_spawn",
            json!({ "prompt": "x", "profile": "a".repeat(65) })
        ),
        Err(Error::TooLong {
            name: "profile",
            ..
        })
    ));
    assert!(matches!(
        build("task_spawn", json!({ "prompt": "x", "profile": 3 })),
        Err(Error::Type {
            name: "profile",
            ..
        })
    ));
}
