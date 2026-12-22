use super::*;
use control::{ControlCommand, Invocation, PrCommand};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

fn log(check: Option<&str>) -> ControlCommand {
    ControlCommand::Pr(PrCommand::Log(check.map(str::to_owned)))
}

#[test]
fn pr_log_reads_the_first_failed_check_or_the_one_named() {
    assert_eq!(parse(&["pr", "log"]).unwrap().command, log(None));
    assert_eq!(
        parse(&["pr", "log", "build"]).unwrap().command,
        log(Some("build"))
    );
    assert_eq!(
        parse(&["pr", "log", "ci / test (ubuntu)"]).unwrap().command,
        log(Some("ci / test (ubuntu)"))
    );
}

#[test]
fn pr_log_takes_the_shared_options() {
    assert_eq!(
        parse(&["pr", "log", "build", "--json", "--window", "2"]).unwrap(),
        Invocation {
            command: log(Some("build")),
            json: true,
            window: Some(2),
        }
    );
}

#[test]
fn pr_log_bounds_its_check_name() {
    // One past the 256 characters a check name may have.
    let long = "x".repeat(257);
    assert!(matches!(
        parse(&["pr", "log", &long]),
        Err(CliError::InvalidValue("CHECK"))
    ));
    assert!(matches!(
        parse(&["pr", "log", ""]),
        Err(CliError::InvalidValue("CHECK"))
    ));
    assert!(parse(&["pr", "log", "build", "extra"]).is_err());
}
