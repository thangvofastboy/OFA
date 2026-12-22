//! `list` and `show` name each task's claude-swap profile, asked and run
//! under, and a root's allowed list, empty meaning any; a spawn's reply
//! names its profile and says what was ignored.
use super::*;
use crate::ledger::TaskLaunch;

#[test]
fn list_and_show_name_profiles_and_the_allowed_list() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(&dir, "done");
    let now = Utc::now();
    let mut store = Store::open(&path).unwrap();
    let launch = TaskLaunch {
        profile: Some("alt".into()),
        ..TaskLaunch::default()
    };
    assert!(store.set_launch(1, &launch, now).unwrap());
    let asked = NewTask {
        profile: Some("work".into()),
        ..new_task("Review", "Review it")
    };
    let asked = store.insert_child(1, &asked, None, now).unwrap().id;
    let listed = Limits {
        allowed_profiles: vec!["alt".into(), "work".into()],
        ..limits()
    };
    let other = store
        .insert_root(&new_task("Other", "Do it"), &listed, None, now)
        .unwrap();
    drop(store);

    let tree = list(&path, Some(1)).unwrap();
    let (text, json) = tree.parts();
    assert!(text.contains("Add CSV [profile alt]"), "{text}");
    assert!(text.contains("Review [profile work]"), "{text}");
    let tasks = json["tasks"].as_array().unwrap();
    assert_eq!(tasks[0]["launch_profile"], "alt");
    assert!(tasks[0].get("profile").is_none(), "{json}");
    // A root's empty list is shown: it allows any enabled profile.
    assert_eq!(tasks[0]["allowed_profiles"], serde_json::json!([]));
    let row = tasks.iter().find(|task| task["id"] == asked).unwrap();
    assert_eq!(row["profile"], "work");
    assert!(row.get("allowed_profiles").is_none(), "{json}");

    let shown = show(&path, 1).unwrap();
    let text = shown.parts().0;
    assert!(text.contains("\nProfile: alt"), "{text}");
    assert!(
        text.contains("\nProfiles sub-agents may use: any enabled one"),
        "{text}"
    );
    let shown = show(&path, other).unwrap();
    let (text, json) = shown.parts();
    assert_eq!(json["allowed_profiles"], serde_json::json!(["alt", "work"]));
    assert!(
        text.contains("\nProfiles sub-agents may use: alt, work"),
        "{text}"
    );
    let shown = show(&path, asked).unwrap();
    assert!(shown.parts().0.contains("\nAsked profile: work"));
}

#[test]
fn a_spawn_reply_names_its_profile_and_the_warning() {
    let spawned = Spawned {
        after: None,
        branch: None,
        id: 4,
        pane: Some("w1:p3".into()),
        profile: Some("alt".into()),
        reason: None,
        state: TaskState::Running,
        warning: None,
    };
    assert_eq!(
        spawned_text(&spawned),
        "Task 4 running, pane w1:p3, profile alt"
    );
    let ignored = Spawned {
        profile: None,
        warning: Some("--profile applies only to Claude agents on this computer; ignored".into()),
        ..spawned
    };
    assert_eq!(
        spawned_text(&ignored),
        "Task 4 running, pane w1:p3\n\
         Warning: --profile applies only to Claude agents on this computer; ignored"
    );
}
