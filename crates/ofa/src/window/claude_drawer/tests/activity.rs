//! The activity sections: drawn from what `apply` took in, only when they
//! have rows, and a later tail's activity replaces the first read's.
use super::*;
use crate::claude_session::activity::{Activity, Job, State, Step, StepStatus};

fn activity() -> Activity {
    Activity {
        changed_files: vec!["src/lib.rs".into()],
        plan: vec![Step {
            status: StepStatus::InProgress,
            text: "Write it".into(),
        }],
        shells: Vec::new(),
        sub_agents: vec![Job {
            ended: None,
            label: "Survey".into(),
            started: None,
            state: State::Running,
        }],
    }
}

fn with_activity(transcript: &str) -> Box<Gathered> {
    let mut gathered = gathered(transcript, false);
    gathered.activity = activity();
    gathered
}

#[gpui::test]
fn sections_with_rows_are_drawn_and_empty_ones_are_not(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    show(
        &view,
        resolved(target("p1"), Ok(with_activity("/t/a.jsonl"))),
        cx,
    );
    for selector in [
        "claude-drawer-plan",
        "claude-drawer-sub-agents",
        "claude-drawer-job",
        "claude-drawer-changed-files",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
    assert!(cx.debug_bounds("claude-drawer-shells").is_none());
}

#[gpui::test]
fn a_session_without_activity_draws_no_section(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    show(
        &view,
        resolved(target("p1"), Ok(gathered("/t/a.jsonl", false))),
        cx,
    );
    for selector in [
        "claude-drawer-plan",
        "claude-drawer-sub-agents",
        "claude-drawer-shells",
        "claude-drawer-changed-files",
    ] {
        assert!(cx.debug_bounds(selector).is_none(), "{selector}");
    }
}

#[test]
fn a_tail_read_replaces_the_activity_and_a_failed_one_keeps_it() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p1");
    drawer.apply(
        resolved(target("p1"), Ok(with_activity("/t/a.jsonl"))),
        &mut kept,
    );
    let mut failed = tail_read(target("p1"), "/t/a.jsonl", tail(MODEL, 1_000));
    if let Found::Tail { activity, .. } = &mut failed.found {
        *activity = None;
    }
    drawer.apply(failed, &mut kept);
    let shown = |drawer: &ClaudeDrawer| match &drawer.session {
        Shown::Session(gathered) => gathered.activity.clone(),
        _ => Activity::default(),
    };
    assert_eq!(shown(&drawer), activity());
    let mut newer = tail_read(target("p1"), "/t/a.jsonl", tail(MODEL, 1_000));
    if let Found::Tail { activity, .. } = &mut newer.found {
        *activity = Some(Activity::default());
    }
    drawer.apply(newer, &mut kept);
    assert_eq!(shown(&drawer), Activity::default());
}

#[test]
fn a_path_splits_into_its_folder_and_file_name() {
    use super::super::activity::split_path;
    assert_eq!(
        split_path("crates/ofa/src/chat.rs"),
        ("crates/ofa/src/", "chat.rs")
    );
    assert_eq!(split_path("C:\\work\\main.rs"), ("C:\\work\\", "main.rs"));
    assert_eq!(split_path("README.md"), ("", "README.md"));
}

/// A long path gives up its folder, never its file name.
#[gpui::test]
fn a_long_changed_path_keeps_its_file_name_in_view(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let mut gathered = with_activity("/t/a.jsonl");
    let folder = "very-long-folder-name/".repeat(20);
    gathered.activity.changed_files = vec![format!("{folder}kept_name.rs")];
    show(&view, resolved(target("p1"), Ok(gathered)), cx);
    let row = cx.debug_bounds("claude-drawer-changed-file").unwrap();
    let name = cx.debug_bounds("claude-drawer-changed-name").unwrap();
    assert!(name.right() <= row.right(), "{name:?} {row:?}");
    assert!(name.left() >= row.left(), "{name:?} {row:?}");
}
