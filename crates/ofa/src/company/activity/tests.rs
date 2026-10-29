#![allow(clippy::unwrap_used)]

use super::*;
use crate::ledger::RunMeta;
use core::prelude::v1::test;

fn company() -> Company {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shop.toml");
    std::fs::write(
        &path,
        "name = \"Shop\"\n[[roles]]\nid = \"dev\"\n\
         [[agents]]\nid = \"ada\"\nname = \"Ada\"\nrole = \"dev\"\n\
         [[agents]]\nid = \"bob\"\nname = \"Bob\"\nrole = \"dev\"\n\
         [[agents]]\nid = \"cy\"\nname = \"Cy\"\nrole = \"dev\"\n\
         [[agents]]\nid = \"di\"\nname = \"Di\"\nrole = \"dev\"\n",
    )
    .unwrap();
    super::super::load_file(&path).unwrap()
}

fn run(member: &str, branch: &str, review: ReviewState) -> OpenRun {
    OpenRun {
        run: branch.into(),
        stored: StoredMeta {
            repo: uuid::Uuid::nil(),
            meta: RunMeta {
                branch: Some(branch.into()),
                member_id: Some(member.into()),
                ..RunMeta::default()
            },
            review,
        },
        started: None,
    }
}

fn workspace(branch: &str, status: AgentStatus) -> ClientShellWorkspace {
    let mut workspace: ClientShellWorkspace = serde_json::from_value(serde_json::json!({
        "workspace_id": branch, "active_tab_id": "t", "new_workspace_cwd": "/",
        "number": 1, "label": branch, "custom_label": false, "branch": branch,
        "git_ahead_behind": null, "tokens": [], "worktree": null, "focused": false,
        "agent_status": "idle"
    }))
    .unwrap();
    workspace.agent_status = status;
    workspace
}

#[test]
fn each_member_shows_their_most_pressing_run() {
    let runs = [
        run("ada", "ada-1", ReviewState::Running),
        run("ada", "ada-2", ReviewState::NeedsReview),
        run("bob", "bob-1", ReviewState::Running),
        run("cy", "cy-1", ReviewState::Approved),
    ];
    let workspaces = [
        workspace("ada-1", AgentStatus::Working),
        workspace("bob-1", AgentStatus::Blocked),
    ];
    let lines = activity(&company(), &runs, &workspaces);
    let of = |id: &str| lines.iter().find(|line| line.member == id).unwrap();
    assert_eq!(of("ada").activity, Activity::Working);
    assert_eq!(of("ada").runs, 2);
    assert_eq!(of("ada").branch.as_deref(), Some("ada-1"));
    assert_eq!(of("bob").activity, Activity::NeedsYou);
    assert_eq!(of("cy").activity, Activity::ToMerge);
    assert_eq!(of("di").activity, Activity::Free);
    assert!(!of("di").activity.busy());
    // File order, every member once.
    let order: Vec<&str> = lines.iter().map(|line| line.member.as_str()).collect();
    assert_eq!(order, ["ada", "bob", "cy", "di"]);
}

#[test]
fn a_run_whose_agent_stopped_is_open_not_working() {
    let runs = [run("ada", "ada-1", ReviewState::Running)];
    let idle = [workspace("ada-1", AgentStatus::Done)];
    assert_eq!(
        activity(&company(), &runs, &idle)[0].activity,
        Activity::Open
    );
    assert_eq!(activity(&company(), &runs, &[])[0].activity, Activity::Open);
    let changes = [run("ada", "ada-1", ReviewState::ChangesRequested)];
    assert_eq!(
        activity(&company(), &changes, &idle)[0].activity,
        Activity::Changes
    );
}

#[test]
fn a_member_is_busy_since_the_run_that_sets_their_state() {
    let at = |hour| {
        DateTime::parse_from_rfc3339(&format!("2026-10-28T{hour:02}:00:00Z"))
            .unwrap()
            .with_timezone(&Utc)
    };
    let mut review = run("ada", "ada-1", ReviewState::NeedsReview);
    review.started = Some(at(8));
    let mut working = run("ada", "ada-2", ReviewState::Running);
    working.started = Some(at(10));
    let workspaces = [workspace("ada-2", AgentStatus::Working)];
    let lines = activity(&company(), &[review, working], &workspaces);
    assert_eq!(lines[0].branch.as_deref(), Some("ada-2"));
    assert_eq!(lines[0].since, Some(at(10)));
    assert_eq!(lines[1].since, None);
}
