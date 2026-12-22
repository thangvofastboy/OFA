//! `list` and `show` say whether a root's tree is paused, which task a
//! re-run re-runs, and the commit a worktree started from.
use super::*;
use crate::ledger::TaskLaunch;

#[test]
fn list_and_show_carry_paused_retry_of_and_base() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(&dir, "done");
    let now = Utc::now();
    let mut store = Store::open(&path).unwrap();
    let launch = TaskLaunch {
        base: Some("abc123".into()),
        ..TaskLaunch::default()
    };
    assert!(store.set_launch(1, &launch, now).unwrap());
    let rerun = NewTask {
        retry_of: Some(2),
        ..new_task("Design it again", "Design")
    };
    let rerun = store.insert_child(1, &rerun, None, now).unwrap().id;
    assert!(store.set_paused(1, true, now).unwrap());
    drop(store);

    let tree = list(&path, Some(1)).unwrap();
    let (text, json) = tree.parts();
    assert!(
        text.contains("#1 running claude:opus Add CSV [paused]"),
        "{text}"
    );
    assert!(text.contains(&format!("#{rerun} ")), "{text}");
    assert!(text.contains("Design it again (re-run of 2)"), "{text}");
    let tasks = json["tasks"].as_array().unwrap();
    assert_eq!(tasks[0]["paused"], true);
    assert_eq!(tasks[0]["base"], "abc123");
    // Only a root says whether its tree is paused.
    assert!(tasks[1].get("paused").is_none(), "{json}");
    assert!(tasks[1].get("retry_of").is_none(), "{json}");
    let rerun_row = tasks.iter().find(|task| task["id"] == rerun).unwrap();
    assert_eq!(rerun_row["retry_of"], 2);

    let root = show(&path, 1).unwrap();
    let (text, json) = root.parts();
    assert_eq!(json["paused"], true);
    assert!(text.contains("\nBase: abc123"), "{text}");
    let shown = show(&path, rerun).unwrap();
    let json = shown.parts().1;
    assert_eq!(json["retry_of"], 2);
    assert!(json.get("paused").is_none(), "{json}");
}

#[test]
fn a_running_root_is_listed_as_not_paused() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(&dir, "done");
    let roots = list(&path, None).unwrap();
    let (text, json) = roots.parts();
    assert_eq!(json["tasks"][0]["paused"], false);
    assert!(!text.contains("[paused]"), "{text}");
}
