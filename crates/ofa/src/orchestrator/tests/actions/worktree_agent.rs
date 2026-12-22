//! The worktree-and-agent launch shared by dispatch and other callers: it
//! keeps no record itself, and its hook sees the worktree before the agent.
use super::*;
use crate::company::Effort;
use crate::orchestrator::actions::worktree_agent::{Launch, launch};

fn wanted<'a>(host: &'a Host, target: &'a ConnectTarget) -> Launch<'a> {
    Launch {
        host,
        target,
        workspace_id: "w1",
        branch: "377-icons",
        base: "0123456789abcdef0123456789abcdef01234567",
        kind: AgentKind::Codex,
        model: Some("gpt-5.5"),
        effort: Some(Effort::High),
        prompt: "Fix the icons.",
        config_dir: None,
        agent_name: "ofa-test",
    }
}

#[test]
fn the_hook_sees_the_worktree_before_the_agent_starts() {
    let dir = tempfile::tempdir().unwrap();
    let host = fake_home(dir.path(), "");
    let target = ConnectTarget::Local;
    let mut seen = Vec::new();
    let created = launch(
        &wanted(&host, &target),
        |created| {
            seen.push((
                created.workspace.workspace_id.clone(),
                created.root_pane.pane_id.clone(),
                calls(dir.path()),
            ));
            Ok(())
        },
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(seen.len(), 1);
    let (workspace, pane, before) = &seen[0];
    assert_eq!((workspace.as_str(), pane.as_str()), ("w9", "p9"));
    assert_eq!(
        before,
        &["worktree create --workspace w1 --branch 377-icons \
             --base 0123456789abcdef0123456789abcdef01234567 --no-focus"]
    );
    assert_eq!(created.workspace.workspace_id, "w9");
    assert_eq!(created.root_pane.pane_id, "p9");
    assert_eq!(created.worktree.path, "/tmp/wt/377-icons");
    // Effort is Claude's alone; the model reaches any agent.
    assert_eq!(
        calls(dir.path())[1..],
        [
            "agent start ofa-test --kind codex --pane p9 --timeout 90000 -- --model gpt-5.5",
            "agent prompt p9 Fix the icons. --wait --until working --until blocked --timeout 15000",
        ]
    );
}

#[test]
fn a_claude_profile_is_selected_in_the_pane_before_the_agent_starts() {
    let dir = tempfile::tempdir().unwrap();
    let host = fake_home(dir.path(), "");
    // A remote target, so no launch is remembered for this machine.
    let target = ConnectTarget::Ssh {
        target: "devbox".into(),
        session: "default".into(),
    };
    let profile = Path::new("/profiles/work dir");
    let mut claude = wanted(&host, &target);
    claude.kind = AgentKind::Claude;
    claude.config_dir = Some(profile);
    launch(&claude, |_| Ok(()), &AtomicBool::new(false)).unwrap();
    assert_eq!(
        calls(dir.path())[1..],
        [
            "pane run p9 export CLAUDE_CONFIG_DIR='/profiles/work dir'",
            "agent start ofa-test --kind claude --pane p9 --timeout 90000 \
             -- --model gpt-5.5 --effort high",
            "agent prompt p9 Fix the icons. --wait --until working --until blocked --timeout 15000",
        ]
    );
}

#[test]
fn a_failing_hook_stops_before_the_agent_starts() {
    let dir = tempfile::tempdir().unwrap();
    let host = fake_home(dir.path(), "");
    let target = ConnectTarget::Local;
    let error = launch(
        &wanted(&host, &target),
        |_| Err(Error::Cancelled),
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(matches!(error, Error::Cancelled));
    assert_eq!(calls(dir.path()).len(), 1);
}

#[test]
fn a_failed_start_leaves_the_worktree_to_the_caller() {
    let dir = tempfile::tempdir().unwrap();
    let host = fake_home(dir.path(), "agent start");
    let target = ConnectTarget::Local;
    let mut hooked = 0;
    let error = launch(
        &wanted(&host, &target),
        |_| {
            hooked += 1;
            Ok(())
        },
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(matches!(
        error,
        Error::Script {
            operation: "Starting the agent",
            ..
        }
    ));
    assert_eq!(hooked, 1);
    let calls = calls(dir.path());
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls[1].starts_with("agent start "));
}
