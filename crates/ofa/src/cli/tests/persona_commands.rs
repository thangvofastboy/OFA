use super::*;
use control::{ControlCommand, Invocation, PersonaCommand};

fn parse(args: &[&str]) -> Result<Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn persona_lists_by_default_and_shows_by_id() {
    assert_eq!(
        parse(&["persona"]).unwrap().command,
        ControlCommand::Persona(PersonaCommand::List)
    );
    assert_eq!(
        parse(&["persona", "list", "--json"]).unwrap(),
        Invocation {
            command: ControlCommand::Persona(PersonaCommand::List),
            json: true,
            window: None,
        }
    );
    assert_eq!(
        parse(&["persona", "show", "code-reviewer"])
            .unwrap()
            .command,
        ControlCommand::Persona(PersonaCommand::Show("code-reviewer".into()))
    );
}

#[test]
fn persona_refuses_bad_arguments() {
    assert_eq!(
        parse(&["persona", "show"]).unwrap_err(),
        CliError::MissingArgument {
            command: "persona",
            what: "ID",
        }
    );
    assert!(matches!(
        parse(&["persona", "delete"]).unwrap_err(),
        CliError::UnknownCommand {
            family: "persona",
            ..
        }
    ));
    assert!(parse(&["persona", "show", "a", "b"]).is_err());
    assert_eq!(
        parse(&["persona", "--help"]).unwrap().command,
        ControlCommand::Help(Some("persona"))
    );
}
