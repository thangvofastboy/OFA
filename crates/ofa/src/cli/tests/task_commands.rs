use super::*;
use crate::{control::LimitsDraft, ledger::ReportStatus};
use control::{ControlCommand, Invocation, ReportText, TaskCommand};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

fn command(args: &[&str]) -> TaskCommand {
    match parse(args).unwrap().command {
        ControlCommand::Task(command) => command,
        other => panic!("{args:?} parsed as {other:?}"),
    }
}

#[test]
fn task_spawn_takes_its_options_anywhere_and_the_rest_as_the_prompt() {
    assert_eq!(
        command(&[
            "task",
            "spawn",
            "--role",
            "code",
            "Implement",
            "--after",
            "2",
            "CSV",
            "export"
        ]),
        TaskCommand::Spawn {
            after: Some(2),
            effort: None,
            kind: None,
            model: None,
            profile: None,
            prompt: "Implement CSV export".into(),
            role: Some("code".into()),
        }
    );
    let invocation = parse(&[
        "task", "spawn", "--kind", "codex", "--model", "gpt-5", "--effort", "high", "x", "--json",
        "--window", "3",
    ])
    .unwrap();
    assert!(invocation.json);
    assert_eq!(invocation.window, Some(3));
    assert!(matches!(
        invocation.command,
        ControlCommand::Task(TaskCommand::Spawn { kind: Some(kind), model: Some(model), effort: Some(effort), .. })
            if kind == "codex" && model == "gpt-5" && effort == "high"
    ));
}

#[test]
fn task_report_defaults_to_done_and_takes_text_or_a_file() {
    assert_eq!(
        command(&["task", "report", "Design", "written"]),
        TaskCommand::Report {
            allow_dirty: false,
            cancel_children: false,
            status: ReportStatus::Done,
            text: ReportText::Text("Design written".into()),
        }
    );
    assert_eq!(
        command(&[
            "task",
            "report",
            "--status",
            "failed",
            "--file",
            "/tmp/r.md",
            "--allow-dirty",
            "--cancel-children",
        ]),
        TaskCommand::Report {
            allow_dirty: true,
            cancel_children: true,
            status: ReportStatus::Failed,
            text: ReportText::File("/tmp/r.md".into()),
        }
    );
    for bad in [
        &["task", "report"][..],
        &["task", "report", "--status", "maybe", "x"],
        &["task", "report", "--file", "/r", "and", "text"],
    ] {
        assert!(parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn task_start_reads_limits_over_the_defaults() {
    assert_eq!(
        command(&[
            "task",
            "start",
            "Add",
            "CSV",
            "export",
            "--repo",
            ".",
            "--kind",
            "claude",
            "--model",
            "opus",
            "--limit",
            "max_running=2",
            "--limit",
            "allowed_kinds=claude, codex",
            "--limit",
            "budget_usd=2.5",
        ]),
        TaskCommand::Start {
            effort: None,
            goal: "Add CSV export".into(),
            kind: Some("claude".into()),
            limits: LimitsDraft {
                allowed_kinds: Some(vec!["claude".into(), "codex".into()]),
                allowed_profiles: None,
                budget_micro_usd: Some(2_500_000),
                max_depth: None,
                max_running: Some(2),
                max_total: None,
            },
            model: Some("opus".into()),
            profile: None,
            repo: Some(".".into()),
        }
    );
    for bad in [
        "max_running=0",
        "max_total=-1",
        "max_children=2",
        "budget_usd=nan",
        "budget_usd=0",
        "max_depth",
    ] {
        assert!(
            parse(&["task", "start", "goal", "--limit", bad]).is_err(),
            "{bad}"
        );
    }
    assert!(parse(&["task", "start"]).is_err());
}

#[test]
fn task_ids_are_positive_and_wait_needs_any_or_one_id() {
    assert_eq!(command(&["task", "show", "7"]), TaskCommand::Show { id: 7 });
    assert_eq!(
        command(&["task", "cancel", "7"]),
        TaskCommand::Cancel { id: 7 }
    );
    assert_eq!(
        command(&["task", "list", "--root", "3"]),
        TaskCommand::List { root: Some(3) }
    );
    assert_eq!(command(&["task", "list"]), TaskCommand::List { root: None });
    assert_eq!(
        command(&["task", "wait", "--any"]),
        TaskCommand::Wait {
            id: None,
            wait: control::MAX_WAIT,
        }
    );
    assert_eq!(
        command(&["task", "wait", "4", "--timeout", "30"]),
        TaskCommand::Wait {
            id: Some(4),
            wait: 30,
        }
    );
    for bad in [
        &["task", "show", "0"][..],
        &["task", "show", "x"],
        &["task", "cancel"],
        &["task", "wait"],
        &["task", "wait", "--any", "4"],
        &["task", "wait", "--any", "--timeout", "601"],
        &["task", "approve", "3"],
        &["task"],
        &["task", "show", "1", "2"],
    ] {
        assert!(parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn task_help_names_every_verb() {
    let invocation = parse(&["task", "--help"]).unwrap();
    assert_eq!(invocation.command, ControlCommand::Help(Some("task")));
}

#[test]
fn task_open_takes_an_optional_positive_id() {
    assert_eq!(command(&["task", "open"]), TaskCommand::Open { id: None });
    assert_eq!(
        command(&["task", "open", "5", "--json"]),
        TaskCommand::Open { id: Some(5) }
    );
    for bad in [
        &["task", "open", "0"][..],
        &["task", "open", "x"],
        &["task", "open", "1", "2"],
    ] {
        assert!(parse(bad).is_err(), "{bad:?}");
    }
}
