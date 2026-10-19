//! `skills`: answered here from the bundled catalog and the saved choice;
//! turning a skill on or off writes or removes its file under the agent
//! folders. OFA need not run.
use super::Output;
use crate::{
    cli::control::{SkillTarget, SkillsCommand},
    skill_library::{self, Category, ENTRIES, Selection},
};
use serde_json::json;

pub(in crate::control::client) fn skills(command: SkillsCommand) -> crate::Result<Output> {
    let mut selection = Selection::load();
    if let SkillsCommand::Set { on, target } = command {
        match target {
            SkillTarget::Category(id) => selection.set_category(Category::parse(&id)?, on),
            SkillTarget::Skill(name) => selection.set(&name, on).map_err(crate::Error::from)?,
        }
        selection.save()?;
        skill_library::apply(&crate::config::home()?, &selection)?;
    }
    let rows: Vec<_> = ENTRIES
        .iter()
        .map(|entry| (entry.category.id(), entry.name, selection.is_on(entry.name)))
        .collect();
    let text = rows
        .iter()
        .map(|(category, name, on)| {
            format!(
                "{:<12}{:<34}{}",
                category,
                name,
                if *on { "on" } else { "off" }
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let data: Vec<_> = rows
        .iter()
        .map(|(category, name, on)| json!({ "category": category, "name": name, "on": on }))
        .collect();
    Output::data(text, &data)
}
