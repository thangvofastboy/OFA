use super::*;
use control::ControlCommand;

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn digest_takes_a_company_and_a_day() {
    assert_eq!(
        parse(&["digest"]).unwrap().command,
        ControlCommand::Digest {
            company: None,
            since: None
        }
    );
    assert_eq!(
        parse(&["digest", "--company", "shop", "--since", "2026-10-01"])
            .unwrap()
            .command,
        ControlCommand::Digest {
            company: Some("shop".into()),
            since: chrono::NaiveDate::from_ymd_opt(2026, 10, 1),
        }
    );
    assert!(parse(&["digest", "--since", "yesterday"]).is_err());
}
