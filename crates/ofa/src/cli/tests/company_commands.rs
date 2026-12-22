use super::*;
use control::{CompanyCommand, ControlCommand, Invocation, OrgCommand};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn company_lists_by_default_shows_and_uses() {
    assert_eq!(
        parse(&["company"]).unwrap().command,
        ControlCommand::Company(CompanyCommand::List)
    );
    assert_eq!(
        parse(&["company", "list", "--json"]).unwrap(),
        Invocation {
            command: ControlCommand::Company(CompanyCommand::List),
            json: true,
            window: None,
        }
    );
    assert_eq!(
        parse(&["company", "show"]).unwrap().command,
        ControlCommand::Company(CompanyCommand::Show(None))
    );
    assert_eq!(
        parse(&["company", "show", "shop"]).unwrap().command,
        ControlCommand::Company(CompanyCommand::Show(Some("shop".into())))
    );
    assert_eq!(
        parse(&["company", "use", "shop", "--window", "3"]).unwrap(),
        Invocation {
            command: ControlCommand::Company(CompanyCommand::Use("shop".into())),
            json: false,
            window: Some(3),
        }
    );
}

#[test]
fn company_refuses_bad_arguments() {
    assert_eq!(
        parse(&["company", "use"]).unwrap_err(),
        CliError::MissingArgument {
            command: "company",
            what: "SLUG",
        }
    );
    assert!(matches!(
        parse(&["company", "fire"]).unwrap_err(),
        CliError::UnknownCommand {
            family: "company",
            ..
        }
    ));
    assert!(parse(&["company", "show", "a", "b"]).is_err());
    assert_eq!(
        parse(&["company", "--help"]).unwrap().command,
        ControlCommand::Help(Some("company"))
    );
}

#[test]
fn org_takes_an_optional_company() {
    assert_eq!(
        parse(&["org"]).unwrap().command,
        ControlCommand::Org(OrgCommand::List(None))
    );
    assert_eq!(
        parse(&["org", "list", "--company", "shop", "--json"])
            .unwrap()
            .command,
        ControlCommand::Org(OrgCommand::List(Some("shop".into())))
    );
    assert!(matches!(
        parse(&["org", "chart"]).unwrap_err(),
        CliError::UnknownCommand { family: "org", .. }
    ));
    assert!(parse(&["org", "--company"]).is_err());
}

#[test]
fn company_init_takes_a_template_and_a_name() {
    assert_eq!(
        parse(&["company", "templates"]).unwrap().command,
        ControlCommand::Company(CompanyCommand::Templates)
    );
    assert_eq!(
        parse(&["company", "init", "seo", "--name", "Acme"])
            .unwrap()
            .command,
        ControlCommand::Company(CompanyCommand::Init {
            template: "seo".into(),
            name: Some("Acme".into()),
        })
    );
    assert!(parse(&["company", "init"]).is_err());
}

#[test]
fn company_generate_takes_a_description_and_a_name() {
    assert_eq!(
        parse(&["company", "generate", "a shoe shop", "--name", "Shoes"])
            .unwrap()
            .command,
        ControlCommand::Company(CompanyCommand::Generate {
            description: "a shoe shop".into(),
            name: Some("Shoes".into()),
        })
    );
    assert!(parse(&["company", "generate"]).is_err());
}
