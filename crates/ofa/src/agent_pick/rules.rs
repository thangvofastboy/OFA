//! How hard a piece of work is, and which skills fit it, from its words.
use super::{Skill, Work};
use crate::company::Effort;

/// How much thought a task needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    Light,
    Normal,
    Heavy,
}

impl Level {
    /// The Claude model alias that suits it.
    pub(crate) fn model(self) -> &'static str {
        match self {
            Self::Light => "haiku",
            Self::Normal => "sonnet",
            Self::Heavy => "opus",
        }
    }

    pub(crate) fn effort(self) -> Effort {
        match self {
            Self::Light => Effort::Low,
            Self::Normal => Effort::Medium,
            Self::Heavy => Effort::High,
        }
    }
}

const HEAVY: [&str; 16] = [
    "architect",
    "architecture",
    "concurrency",
    "design",
    "migrate",
    "migration",
    "performance",
    "principal",
    "redesign",
    "refactor",
    "rewrite",
    "scalability",
    "security",
    "vulnerability",
    "breaking",
    "lead",
];

const LIGHT: [&str; 16] = [
    "bump",
    "chore",
    "comment",
    "docs",
    "documentation",
    "format",
    "lint",
    "readme",
    "rename",
    "style",
    "typo",
    "writer",
    "triage",
    "support",
    "cleanup",
    "wording",
];

/// Words the matching ignores.
const STOP: [&str; 24] = [
    "a", "an", "and", "the", "to", "of", "in", "on", "for", "with", "from", "is", "it", "this",
    "that", "use", "when", "or", "be", "as", "by", "at", "are", "your",
];

/// Lowercase alphanumeric words of `text`, without stop words or one-letter
/// words.
pub(super) fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() > 1)
        .map(str::to_lowercase)
        .filter(|word| !STOP.contains(&word.as_str()))
        .collect()
}

fn work_words(work: &Work) -> Vec<String> {
    let mut all = words(&work.title);
    for label in &work.labels {
        all.extend(words(label));
    }
    all.extend(words(&work.role));
    if let Some(persona) = &work.persona {
        all.extend(words(persona));
    }
    all
}

/// How much thought `work` needs: any heavy word makes it heavy, else any
/// light word makes it light, else normal.
pub(crate) fn level(work: &Work) -> Level {
    let all = work_words(work);
    if all.iter().any(|word| HEAVY.contains(&word.as_str())) {
        Level::Heavy
    } else if all.iter().any(|word| LIGHT.contains(&word.as_str())) {
        Level::Light
    } else {
        Level::Normal
    }
}

/// Up to `limit` of `skills` whose name shares a word with the work, or whose
/// description shares two, best first and then by name.
pub(super) fn match_skills(work: &Work, skills: &[Skill], limit: usize) -> Vec<String> {
    let wanted = work_words(work);
    let mut scored: Vec<(usize, &str)> = skills
        .iter()
        .filter_map(|skill| {
            let named = skill
                .name_words
                .iter()
                .filter(|word| wanted.contains(word))
                .count();
            let described = skill
                .description_words
                .iter()
                .filter(|word| wanted.contains(word))
                .count();
            (named >= 1 || described >= 2).then_some((named * 3 + described, skill.name.as_str()))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, name)| name.to_owned())
        .collect()
}
