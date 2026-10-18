use super::*;
use crate::{
    company::{Company, Member, Mode, Permissions, Role, Setting, Tuning},
    orchestrator::{Assignment, Snapshot, dispatch_request},
    teleport::AgentKind,
};
use std::sync::Arc;

fn company(tuning: Tuning, review_only: bool) -> Company {
    Company {
        agents: vec![Member {
            host: None,
            id: "ada".into(),
            kind: None,
            model: None,
            name: "Ada".into(),
            persona: None,
            reports_to: None,
            role: "r".into(),
            tuning,
        }],
        roles: vec![Role {
            id: "r".into(),
            name: "R".into(),
            permissions: Permissions {
                dispatch: !review_only,
                review: true,
                ..Permissions::default()
            },
        }],
        slug: "shop".into(),
        ..Company::default()
    }
}

fn request(company: &Company, member: Option<&str>) -> DispatchRequest {
    let issue = item(&github(), "7", "Fix the typo");
    let snapshot = Snapshot {
        installed: Some(Arc::new(vec![AgentKind::Codex])),
        ..Snapshot::default()
    };
    dispatch_request(
        &snapshot,
        &issue,
        Assignment {
            company,
            member,
            persona: Some("code-reviewer"),
            kind: AgentKind::Claude,
            model: None,
            workspace_id: "w1".into(),
            home: None,
        },
    )
}

#[test]
fn a_plain_member_or_none_carries_no_tuning() {
    let plain = company(Tuning::default(), false);
    assert!(request(&plain, Some("ada")).tuning.is_none());
    assert!(request(&plain, None).tuning.is_none());
    assert!(request(&plain, Some("ghost")).tuning.is_none());
}

#[test]
fn a_tuned_member_carries_its_settings_and_the_work() {
    let tuned = company(
        Tuning {
            mode: Mode::Auto,
            profile: Setting::Auto,
            ..Tuning::default()
        },
        true,
    );
    let carried = request(&tuned, Some("ada")).tuning.unwrap();
    assert_eq!(carried.member.id, "ada");
    assert_eq!(carried.installed, [AgentKind::Codex]);
    assert_eq!(carried.work.title, "Fix the typo");
    assert_eq!(carried.work.labels, ["bug"]);
    assert_eq!(carried.work.role, "r");
    assert_eq!(carried.work.persona.as_deref(), Some("code-reviewer"));
    // A role that reviews without dispatching is a reviewer.
    assert!(carried.work.reviewer);
    let worker = company(
        Tuning {
            mode: Mode::Auto,
            ..Tuning::default()
        },
        false,
    );
    assert!(!request(&worker, Some("ada")).tuning.unwrap().work.reviewer);
}
