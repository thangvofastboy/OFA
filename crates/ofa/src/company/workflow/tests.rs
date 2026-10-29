#![allow(clippy::unwrap_used)]

use super::*;
use crate::{
    company::Member,
    ledger::{ReviewState, RunMeta, StoredMeta},
};
use core::prelude::v1::test;
use herdr_client::protocol::AgentStatus;

fn company() -> Company {
    let member = |id: &str| Member {
        host: None,
        id: id.into(),
        kind: None,
        model: None,
        name: id.to_uppercase(),
        persona: None,
        reports_to: None,
        role: "dev".into(),
        tuning: Default::default(),
    };
    Company {
        slug: "shop".into(),
        agents: vec![member("ada"), member("bob")],
        ..Company::default()
    }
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
fn each_run_is_a_card_at_its_stage() {
    let open = [
        run("ada", "a1", ReviewState::Running),
        run("ada", "a2", ReviewState::NeedsReview),
        run("bob", "b1", ReviewState::Running),
        run("bob", "b2", ReviewState::Approved),
        run("bob", "b3", ReviewState::ChangesRequested),
        run("gone", "g1", ReviewState::Running),
    ];
    let done = [run("ada", "a0", ReviewState::Merged)];
    let workspaces = [
        workspace("a1", AgentStatus::Working),
        workspace("b1", AgentStatus::Blocked),
    ];
    let cards = board(&company(), &open, &done, &workspaces);
    let stages: Vec<(&str, Stage)> = cards
        .iter()
        .map(|card| (card.run.run.as_str(), card.stage))
        .collect();
    assert_eq!(
        stages,
        [
            ("a1", Stage::Working),
            ("a2", Stage::InReview),
            ("b1", Stage::NeedsYou),
            ("b2", Stage::ToMerge),
            ("b3", Stage::Changes),
            ("a0", Stage::Done),
        ],
        "a former member's run is left out"
    );
    assert_eq!(cards[0].member(), "ada");
}

#[test]
fn progress_grows_toward_the_merge() {
    let reached: Vec<usize> = Stage::ALL.iter().map(|stage| stage.reached()).collect();
    assert!(reached.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_eq!(Stage::Done.reached(), STEPS);
    assert_eq!(Stage::Done.activity(), None);
    assert!(
        Stage::ALL
            .iter()
            .filter(|stage| **stage != Stage::Done)
            .all(|stage| stage.activity().is_some())
    );
}
