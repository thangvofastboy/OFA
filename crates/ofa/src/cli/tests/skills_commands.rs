use super::*;
use control::{ControlCommand, SkillTarget, SkillsCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn skills_lists_by_default_and_turns_a_skill_or_category_on_or_off() {
    assert_eq!(
        parse(&["skills"]).unwrap().command,
        ControlCommand::Skills(SkillsCommand::List)
    );
    assert_eq!(
        parse(&["skills", "enable", "redteam"]).unwrap().command,
        ControlCommand::Skills(SkillsCommand::Set {
            on: true,
            target: SkillTarget::Skill("redteam".into())
        })
    );
    assert_eq!(
        parse(&["skills", "disable", "--category", "testing"])
            .unwrap()
            .command,
        ControlCommand::Skills(SkillsCommand::Set {
            on: false,
            target: SkillTarget::Category("testing".into())
        })
    );
}

#[test]
fn skills_needs_a_target_and_knows_only_its_verbs() {
    assert!(parse(&["skills", "enable"]).is_err());
    assert!(matches!(
        parse(&["skills", "install"]),
        Err(CliError::UnknownCommand {
            family: "skills",
            ..
        })
    ));
}
