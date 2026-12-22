#![allow(clippy::unwrap_used)]
use super::*;
use crate::teleport::AgentKind;
use std::ffi::OsString;

mod dialog_open;
mod open;
mod profiles;

fn env<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
    move |name| {
        vars.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| OsString::from(value))
    }
}

fn session(name: &str, development: bool) -> ConnectTarget {
    ConnectTarget::Session {
        name: name.into(),
        development,
    }
}

fn code(response: &Response) -> ErrorCode {
    match response {
        Response::Error { code, .. } => *code,
        other => panic!("{other:?}"),
    }
}

#[test]
fn pin_names_the_session_local_resolves_to() {
    assert_eq!(
        OrchestratorView::pin_task_target(&ConnectTarget::Local, env(&[])),
        Some(ConnectTarget::Local)
    );
    assert_eq!(
        OrchestratorView::pin_task_target(&ConnectTarget::Local, env(&[("HERDR_SESSION", "work")])),
        Some(session("work", false))
    );
    for overridden in ["HERDR_SOCKET_PATH", "HERDR_CLIENT_SOCKET_PATH"] {
        assert_eq!(
            OrchestratorView::pin_task_target(
                &ConnectTarget::Local,
                env(&[(overridden, "/tmp/s")])
            ),
            None
        );
    }
    let ssh = ConnectTarget::Ssh {
        target: "box".into(),
        session: "default".into(),
    };
    assert_eq!(
        OrchestratorView::pin_task_target(&ssh, env(&[])),
        Some(ssh.clone())
    );
    assert_eq!(
        OrchestratorView::pin_task_target(&session("work", false), env(&[])),
        Some(session("work", false))
    );
    // A development session's name would read back as the release one's.
    assert_eq!(
        OrchestratorView::pin_task_target(&session("work", true), env(&[])),
        None
    );
    assert_eq!(
        OrchestratorView::pin_task_target(&ConnectTarget::Socket("/tmp/s".into()), env(&[])),
        None
    );
}

#[test]
fn a_pinned_session_reads_back_as_itself() {
    for target in [ConnectTarget::Local, session("work", false)] {
        let (host, session) = crate::orchestrator::place(&target);
        assert_eq!(
            crate::orchestrator::target_at(host.as_deref(), session.as_deref()),
            target
        );
    }
}

#[test]
fn start_checks_the_goal_supervisor_and_limits() {
    let config = Tasks::default();
    let draft = StartDraft {
        goal: "  Add CSV export  ".into(),
        limits: LimitsDraft {
            allowed_kinds: Some(vec!["Codex".into(), "claude".into(), "codex".into()]),
            max_running: Some(1),
            ..LimitsDraft::default()
        },
        ..StartDraft::default()
    };
    let (agent, goal, limits) = check(&draft, &config).unwrap();
    assert_eq!(goal, "Add CSV export");
    assert_eq!(agent.role.as_deref(), Some("plan"));
    assert_eq!(limits.max_running, 1);
    assert_eq!(limits.max_total, tasks::default_limits(&config).max_total);
    assert_eq!(limits.allowed_kinds, ["claude", "codex"]);
    let codex = StartDraft {
        kind: Some("codex".into()),
        ..draft.clone()
    };
    let (agent, ..) = check(&codex, &config).unwrap();
    assert_eq!((agent.kind, agent.role), (AgentKind::Codex, None));
    for bad in [
        StartDraft {
            goal: " ".into(),
            ..draft.clone()
        },
        StartDraft {
            goal: "x".repeat(MAX_TEXT_BYTES + 1),
            ..draft.clone()
        },
        StartDraft {
            kind: Some("robot".into()),
            ..draft.clone()
        },
        StartDraft {
            model: Some("bad model".into()),
            ..draft.clone()
        },
        StartDraft {
            limits: LimitsDraft {
                max_depth: Some(0),
                ..LimitsDraft::default()
            },
            ..draft.clone()
        },
        StartDraft {
            limits: LimitsDraft {
                allowed_kinds: Some(vec!["robot".into()]),
                ..LimitsDraft::default()
            },
            ..draft.clone()
        },
        StartDraft {
            limits: LimitsDraft {
                budget_micro_usd: Some(-1),
                ..LimitsDraft::default()
            },
            ..draft.clone()
        },
    ] {
        let refused = check(&bad, &config).err().unwrap();
        assert_eq!(code(&refused), ErrorCode::InvalidRequest, "{bad:?}");
    }
}

#[test]
fn engine_refusals_keep_their_kind_and_causes() {
    let outside = refusal(&tasks::Error::NotTaskPane {
        pane: "w1:p2".into(),
    });
    assert_eq!(code(&outside), ErrorCode::NotFound);
    assert_eq!(
        code(&refusal(&tasks::Error::NoAgent)),
        ErrorCode::InvalidRequest
    );
    assert_eq!(
        code(&refusal(&tasks::Error::UnsupportedTarget)),
        ErrorCode::Unsupported
    );
    let dirty = refusal(&tasks::Error::DirtyWorktree { id: 2 });
    assert_eq!(code(&dirty), ErrorCode::Failed);
    let launch = refusal(&tasks::Error::LaunchFailed {
        id: 3,
        marked: true,
        source: Box::new(tasks::Error::UnsupportedHost),
    });
    let Response::Error { code, message } = launch else {
        panic!()
    };
    assert_eq!(code, ErrorCode::Failed);
    assert_eq!(
        message,
        "Task 3 could not start its agent: This host cannot run task agents"
    );
}

#[test]
fn the_start_dialog_is_filled_with_the_plan_role_and_only_the_limits_given() {
    let config = Tasks::default();
    let draft = StartDraft {
        goal: " Add CSV export ".into(),
        limits: LimitsDraft {
            allowed_kinds: Some(vec!["Codex".into()]),
            max_running: Some(2),
            ..LimitsDraft::default()
        },
        ..StartDraft::default()
    };
    let (plan, ..) = check(&draft, &config).unwrap();
    let filled = prefill(&draft, &config).unwrap();
    assert_eq!(filled.goal, "Add CSV export");
    assert_eq!((filled.kind, filled.model), (Some(plan.kind), plan.model));
    assert_eq!(filled.allowed_kinds, Some(vec![AgentKind::Codex]));
    assert_eq!(filled.max_running, Some(2));
    assert_eq!(
        (filled.max_total, filled.max_depth, filled.budget_micro_usd),
        (None, None, None)
    );
    let effort = StartDraft {
        effort: Some("high".into()),
        ..draft
    };
    let refused = prefill(&effort, &config).err().unwrap();
    assert_eq!(code(&refused), ErrorCode::InvalidRequest);
}

/// A ledger whose running root 1 runs in pane `w1:p1` of this machine's
/// default session, with child 2 that reported done; and the caller there.
fn waiting_ledger(dir: &tempfile::TempDir) -> (PathBuf, i64, i64, tasks::Caller) {
    use crate::ledger::{NewTask, ReasonChange, ReportStatus, Store, TaskLaunch, TaskState};
    let new_task = |title: &str| NewTask {
        repo: "/work/app".into(),
        title: title.into(),
        prompt: "Do it".into(),
        role: None,
        kind: "claude".into(),
        model: None,
        effort: None,
        profile: None,
        retry_of: None,
    };
    let path = dir.path().join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let now = chrono::Utc::now();
    let limits = Limits {
        max_running: 3,
        max_total: 12,
        max_depth: 2,
        allowed_kinds: vec!["claude".into()],
        allowed_profiles: Vec::new(),
        budget_micro_usd: None,
    };
    let root = store
        .insert_root(&new_task("Root"), &limits, None, now)
        .unwrap();
    let running = |store: &mut Store, id| {
        store
            .transition(
                id,
                &[TaskState::Starting],
                TaskState::Running,
                ReasonChange::Keep,
                now,
            )
            .unwrap()
    };
    assert!(running(&mut store, root));
    let launch = TaskLaunch {
        host: None,
        session: None,
        workspace: Some("w1".into()),
        pane: Some("w1:p1".into()),
        terminal: None,
        agent_name: None,
        worktree: None,
        branch: None,
        base: None,
        profile: None,
    };
    assert!(store.set_launch(root, &launch, now).unwrap());
    let child = store
        .insert_child(root, &new_task("Child"), None, now)
        .unwrap()
        .id;
    assert!(running(&mut store, child));
    store
        .close(
            child,
            &[TaskState::Running],
            ReportStatus::Done,
            "ok",
            false,
            now,
        )
        .unwrap();
    let caller = tasks::Caller {
        host: None,
        pane: "w1:p1".into(),
        session: None,
    };
    (path, root, child, caller)
}

#[test]
fn wait_takes_each_ended_sub_task_once_and_only_for_a_listening_caller() {
    let dir = tempfile::tempdir().unwrap();
    let (path, root, child, caller) = waiting_ledger(&dir);
    let config = Tasks::default();
    let wait = |id: Option<i64>, listening: &dyn Fn() -> bool| {
        with_env(&path, &config, |env| {
            wait_for(env, &caller, id, Duration::ZERO, listening)
        })
    };
    let nothing = Reply::Ended(Ended::default());
    // A caller that stopped waiting takes nothing, so the notice stays owed.
    assert_eq!(wait(None, &|| false).unwrap(), nothing);
    let taken = wait(None, &|| true).unwrap();
    let Reply::Ended(ended) = &taken else {
        panic!("{taken:?}")
    };
    let ids: Vec<i64> = ended.tasks.iter().map(|task| task.id).collect();
    assert_eq!(ids, [child]);
    // Taken once: neither a pass nor another wait hands it out again.
    assert_eq!(wait(None, &|| true).unwrap(), nothing);
    // Named, it is said at once, as it already ended.
    assert_eq!(wait(Some(child), &|| true).unwrap(), taken);
    // Only the caller's own sub-tasks can be waited for.
    assert!(matches!(
        wait(Some(root), &|| true),
        Err(tasks::Error::NotFound { id }) if id == root
    ));
}
