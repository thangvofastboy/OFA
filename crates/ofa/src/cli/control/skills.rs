//! `skills`: the bundled skill library, listed, and turned on or off by skill
//! or by category.
use super::{Args, CliError, unknown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkillTarget {
    Category(String),
    Pack(String),
    Skill(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkillsCommand {
    List,
    Packs,
    Set { on: bool, target: SkillTarget },
}

pub(super) fn skills(args: &mut Args) -> Result<SkillsCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(SkillsCommand::List);
    };
    let on = match verb.to_str() {
        Some("list") => return Ok(SkillsCommand::List),
        Some("packs") => return Ok(SkillsCommand::Packs),
        Some("enable") => true,
        Some("disable") => false,
        _ => return Err(unknown("skills", verb)),
    };
    let target = match (args.text_option("--category")?, args.text_option("--pack")?) {
        (Some(_), Some(_)) => return Err(CliError::InvalidValue("--category with --pack")),
        (Some(id), None) => SkillTarget::Category(id),
        (None, Some(id)) => SkillTarget::Pack(id),
        (None, None) => SkillTarget::Skill(args.required_text("SKILL")?),
    };
    Ok(SkillsCommand::Set { on, target })
}
