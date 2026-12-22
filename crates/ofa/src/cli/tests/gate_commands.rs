use super::*;
use crate::gates::GateKind;
use control::{ControlCommand, GateCommand, Invocation};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn gate_status_reads_a_run_and_gate_run_names_the_gate() {
    assert_eq!(
        parse(&[
            "gate", "status", "--run", "r1", "--repo", "/src/app", "--json"
        ])
        .unwrap(),
        Invocation {
            command: ControlCommand::Gate(GateCommand::Status {
                run: "r1".into(),
                repo: Some("/src/app".into()),
            }),
            json: true,
            window: None,
        }
    );
    assert_eq!(
        parse(&["gate", "run", "e2e", "--run", "r1"])
            .unwrap()
            .command,
        ControlCommand::Gate(GateCommand::Run {
            gate: GateKind::E2e,
            run: "r1".into(),
        })
    );
    assert_eq!(
        parse(&["gate", "--run", "r1", "run", "review", "--window", "3"]).unwrap(),
        Invocation {
            command: ControlCommand::Gate(GateCommand::Run {
                gate: GateKind::Review,
                run: "r1".into(),
            }),
            json: false,
            window: Some(3),
        }
    );
}

#[test]
fn gate_refuses_what_it_cannot_take() {
    assert!(matches!(
        parse(&["gate", "status"]),
        Err(CliError::MissingValue("--run"))
    ));
    assert!(matches!(
        parse(&["gate", "run", "lint", "--run", "r1"]),
        Err(CliError::InvalidValue("checks|e2e|review"))
    ));
    assert!(matches!(
        parse(&["gate", "run", "e2e"]),
        Err(CliError::MissingValue("--run"))
    ));
    assert!(matches!(
        parse(&["gate", "run", "e2e", "--run", "r1", "--repo", "/x"]),
        Err(CliError::UnknownOption(_))
    ));
    assert!(matches!(
        parse(&["gate"]),
        Err(CliError::InvalidValue("status|run"))
    ));
    assert!(matches!(
        parse(&["gate", "stop", "--run", "r1"]),
        Err(CliError::UnknownCommand { family: "gate", .. })
    ));
    let long = "r".repeat(crate::ledger::MAX_RUN_CHARS + 1);
    assert!(matches!(
        parse(&["gate", "status", "--run", &long]),
        Err(CliError::InvalidValue("--run"))
    ));
    assert!(matches!(
        parse(&["gate", "--help"]).unwrap().command,
        ControlCommand::Help(Some("gate"))
    ));
}
