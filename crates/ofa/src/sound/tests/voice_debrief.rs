use crate::sound::voice_debrief::{DebriefSummary, script};
use std::path::Path;

fn summary(files: Option<usize>) -> DebriefSummary {
    DebriefSummary {
        task: "Refactor auth".to_owned(),
        workspace: "wt-auth".to_owned(),
        files_changed: files,
    }
}

#[test]
fn the_script_names_the_task_and_the_changes_it_knows() {
    assert_eq!(
        script(&summary(Some(4))),
        "Refactor auth in wt-auth. 4 files are changed."
    );
    assert_eq!(
        script(&summary(Some(1))),
        "Refactor auth in wt-auth. One file is changed."
    );
    assert_eq!(
        script(&summary(Some(0))),
        "Refactor auth in wt-auth. No files are changed."
    );
}

#[test]
fn an_unknown_change_count_is_left_unsaid_not_guessed() {
    assert_eq!(script(&summary(None)), "Refactor auth in wt-auth.");
}

#[test]
fn the_workspace_is_the_checkouts_folder_name() {
    let made = DebriefSummary::new("Task", Path::new("/home/u/project/wt-1"));
    assert_eq!(made.workspace, "wt-1");
    assert_eq!(made.files_changed, None);
}
