//! `skills`: answered here from the bundled catalog and the saved choice;
//! turning a skill on or off writes or removes its file under the agent
//! folders. OFA need not run.
use super::Output;
use crate::{
    cli::control::{SkillTarget, SkillsCommand},
    skill_library::{self, Category, ENTRIES, PACKS, Pack, Selection},
};
use serde_json::json;

pub(in crate::control::client) fn skills(command: SkillsCommand) -> crate::Result<Output> {
    if command == SkillsCommand::Packs {
        let text = PACKS
            .iter()
            .map(|pack| {
                let categories: Vec<_> = pack.categories.iter().map(|c| c.id()).collect();
                format!("{:<12}{}", pack.id, categories.join(", "))
            })
            .collect::<Vec<_>>()
            .join("\n");
        let data: Vec<_> = PACKS
            .iter()
            .map(|pack| {
                let categories: Vec<_> = pack.categories.iter().map(|c| c.id()).collect();
                json!({ "pack": pack.id, "categories": categories })
            })
            .collect();
        return Output::data(text, &data);
    }
    let mut selection = Selection::load();
    if let SkillsCommand::Set { on, target } = command {
        match target {
            SkillTarget::Pack(id) => selection.set_pack(Pack::parse(&id)?, on),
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
