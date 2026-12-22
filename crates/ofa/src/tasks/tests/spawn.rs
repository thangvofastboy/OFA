use super::*;
use crate::ledger::Reason;

#[test]
fn start_records_the_root_and_starts_the_supervisor_from_head() {
    let fixture = Fixture::new("");
    let started = fixture.root(limits(3, 12, 2));
    assert_eq!(
        started,
        Started {
            branch: "ofa/t1-supervisor".into(),
            id: 1,
            pane: "p1".into(),
            warning: None,
        }
    );
    let calls = fixture.calls();
    let head = fixture.commit("HEAD");
    assert_eq!(
        creates(&calls),
        [&format!(
            "worktree create --workspace w1 --branch ofa/t1-supervisor --base {head} --no-focus"
        )]
    );
    assert!(calls.iter().any(|call| {
        call.starts_with("agent start ofa-")
            && call.ends_with(" --kind claude --pane p1 --timeout 90000 -- --model opus")
    }));
    let root = fixture.task(1);
    assert_eq!(root.state, TaskState::Running);
    assert_eq!(root.pane.as_deref(), Some("p1"));
    assert_eq!(root.workspace.as_deref(), Some("w11"));
    assert_eq!(root.branch.as_deref(), Some("ofa/t1-supervisor"));
    assert_eq!(root.host, None);
    assert_eq!(root.title, "Add CSV export to the reports page");
    assert!(
        root.agent_name
            .as_deref()
            .is_some_and(|name| name.starts_with("ofa-"))
    );
    assert_eq!(fixture.timeline(1), [TimelineKind::TaskSpawned]);
}

#[test]
fn start_asks_the_company_policy_first() {
    let fixture = Fixture::new("");
    let mut request = fixture.start_request(limits(3, 12, 2));
    let mut company = Company::implicit();
    company.repos = vec![crate::company::RepoRule {
        path_or_remote: "/elsewhere".into(),
        ..crate::company::RepoRule::default()
    }];
    request.company = Arc::new(company);
    let refused = fixture.with(|env| start(env, &request)).unwrap_err();
    assert!(matches!(refused, Error::Policy(_)), "{refused:?}");
    assert!(fixture.calls().is_empty());
    assert!(fixture.store().task(1).unwrap().is_none());
}

#[test]
fn a_child_starts_from_its_parents_branch_in_the_repositorys_workspace() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    let supervisor = fixture.repo.parent().unwrap().join("home/wt1");
    git(
        &supervisor,
        &["commit", "-q", "--allow-empty", "-m", "plan"],
    );
    let spawned = fixture
        .spawn("p1", role("design", "Design the dialog"))
        .unwrap();
    assert_eq!(
        spawned,
        Spawned {
            after: None,
            branch: Some("ofa/t2-design".into()),
            id: 2,
            pane: Some("p2".into()),
            profile: None,
            reason: None,
            state: TaskState::Running,
            warning: None,
        }
    );
    let base = fixture.commit("ofa/t1-supervisor");
    assert_ne!(base, fixture.commit("HEAD"));
    let calls = fixture.calls();
    // The caller sits in linked worktree w11; Herdr creates worktrees from
    // the repository's main checkout, w1.
    assert_eq!(
        creates(&calls)[1],
        &format!("worktree create --workspace w1 --branch ofa/t2-design --base {base} --no-focus")
    );
    assert!(
        calls
            .iter()
            .any(|call| call.ends_with(" --kind codex --pane p2 --timeout 90000"))
    );
    let child = fixture.task(2);
    assert_eq!((child.parent_id, child.depth), (Some(1), 1));
    assert_eq!(child.role.as_deref(), Some("design"));
    assert_eq!(child.kind, "codex");
    assert_eq!(fixture.timeline(2), [TimelineKind::TaskSpawned]);
    let json = serde_json::to_value(&spawned).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"branch": "ofa/t2-design", "id": 2, "pane": "p2", "state": "running"})
    );
}

#[test]
fn only_a_running_tasks_pane_may_spawn() {
    let fixture = Fixture::new("");
    let refused = fixture.spawn("p1", role("code", "x")).unwrap_err();
    assert!(matches!(refused, Error::NotTaskPane { pane } if pane == "p1"));
    fixture.root(limits(3, 12, 2));
    let before = fixture.calls().len();
    let refused = fixture.spawn("p99", role("code", "x")).unwrap_err();
    assert!(matches!(refused, Error::NotTaskPane { .. }));
    let elsewhere = Caller {
        host: Some("build-box".into()),
        ..caller("p1")
    };
    let refused = fixture
        .with(|env| spawn(env, &elsewhere, &role("code", "x")))
        .unwrap_err();
    assert!(matches!(refused, Error::NotTaskPane { .. }));
    assert_eq!(fixture.calls().len(), before);
    assert_eq!(fixture.store().children(1).unwrap(), []);
}

#[test]
fn a_kind_outside_the_allowed_list_waits_for_approval_without_launching() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    let spawned = fixture.spawn("p1", kind("gemini", "Try it")).unwrap();
    assert_eq!(
        (spawned.state, spawned.reason, spawned.pane.clone()),
        (
            TaskState::AwaitingApproval,
            Some(Reason::KindNotAllowed),
            None
        )
    );
    assert_eq!(creates(&fixture.calls()).len(), 1);
    let json = serde_json::to_value(&spawned).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"id": 2, "reason": "kind_not_allowed", "state": "awaiting_approval"})
    );
}

#[test]
fn the_running_limit_holds_in_the_sink() {
    let fixture = Fixture::new("");
    fixture.root(limits(1, 12, 2));
    assert_eq!(
        fixture.spawn("p1", role("code", "a")).unwrap().state,
        TaskState::Running
    );
    let second = fixture.spawn("p1", role("code", "b")).unwrap();
    assert_eq!(
        (second.state, second.reason),
        (TaskState::AwaitingApproval, Some(Reason::MaxRunning))
    );
    assert_eq!(creates(&fixture.calls()).len(), 2);
}

#[test]
fn the_depth_limit_holds_for_grandchildren() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 1));
    assert_eq!(
        fixture
            .spawn("p1", role("plan", "a"))
            .unwrap()
            .pane
            .as_deref(),
        Some("p2")
    );
    let grandchild = fixture.spawn("p2", role("code", "b")).unwrap();
    assert_eq!(
        (grandchild.state, grandchild.reason),
        (TaskState::AwaitingApproval, Some(Reason::MaxDepth))
    );
}

#[test]
fn the_total_limit_holds() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 1, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    let over = fixture.spawn("p1", role("code", "b")).unwrap();
    assert_eq!(
        (over.state, over.reason),
        (TaskState::AwaitingApproval, Some(Reason::MaxTotal))
    );
}

#[test]
fn a_child_after_a_running_task_is_queued_without_launching() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("design", "a")).unwrap();
    let queued = fixture
        .spawn(
            "p1",
            SpawnRequest {
                after: Some(2),
                ..role("code", "b")
            },
        )
        .unwrap();
    assert_eq!((queued.state, queued.after), (TaskState::Queued, Some(2)));
    assert_eq!(creates(&fixture.calls()).len(), 2);
}

#[test]
fn a_child_after_a_done_task_starts_from_that_tasks_branch() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("design", "a")).unwrap();
    let design = fixture.repo.parent().unwrap().join("home/wt2");
    git(&design, &["commit", "-q", "--allow-empty", "-m", "design"]);
    fixture.report("p2", done("Designed")).unwrap();
    let code = fixture
        .spawn(
            "p1",
            SpawnRequest {
                after: Some(2),
                ..role("code", "b")
            },
        )
        .unwrap();
    assert_eq!(code.state, TaskState::Running);
    let base = fixture.commit("ofa/t2-design");
    assert_ne!(base, fixture.commit("ofa/t1-supervisor"));
    assert!(creates(&fixture.calls())[2].contains(&format!("--base {base} ")));
}

#[test]
fn a_task_that_is_not_running_cannot_spawn() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    rusqlite::Connection::open(&fixture.ledger)
        .unwrap()
        .execute("UPDATE tasks SET state = 'starting' WHERE id = 1", [])
        .unwrap();
    let refused = fixture.spawn("p1", role("code", "a")).unwrap_err();
    assert!(matches!(
        refused,
        Error::CallerNotRunning {
            id: 1,
            state: TaskState::Starting
        }
    ));
    assert_eq!(creates(&fixture.calls()).len(), 1);
}
