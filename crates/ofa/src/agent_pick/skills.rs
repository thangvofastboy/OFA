//! The skills installed for Claude Code: `~/.claude/skills/<name>/SKILL.md`,
//! whose front matter carries a `description`.
use super::rules::words;
use std::{fs, path::Path};

/// The most skills read.
const MAX_SKILLS: usize = 512;
/// How much of a skill file is read for its description.
const READ: u64 = 8 * 1024;

/// An installed skill, reduced to the words that match it to work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Skill {
    pub(crate) description_words: Vec<String>,
    pub(crate) name: String,
    pub(crate) name_words: Vec<String>,
}

impl Skill {
    pub(super) fn parse(name: &str, text: &str) -> Self {
        let description = text
            .lines()
            .skip_while(|line| line.trim() != "---")
            .skip(1)
            .take_while(|line| line.trim() != "---")
            .find_map(|line| line.trim().strip_prefix("description:"))
            .unwrap_or_default();
        Self {
            description_words: words(description),
            name: name.to_owned(),
            name_words: words(name),
        }
    }
}

/// The skills under `home`'s `.claude/skills`, by name. Blocks.
pub(crate) fn installed_skills(home: &Path) -> Vec<Skill> {
    let Ok(entries) = fs::read_dir(home.join(".claude").join("skills")) else {
        return Vec::new();
    };
    let mut skills: Vec<Skill> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if !crate::company::valid_name(&name) {
                return None;
            }
            let file = fs::File::open(entry.path().join("SKILL.md")).ok()?;
            let mut text = String::new();
            std::io::Read::read_to_string(&mut std::io::Read::take(file, READ), &mut text).ok()?;
            Some(Skill::parse(&name, &text))
        })
        .collect();
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    skills.truncate(MAX_SKILLS);
    skills
}
