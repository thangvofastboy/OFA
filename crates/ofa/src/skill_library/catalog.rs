//! The bundled skills, each from `skills/library/<name>/SKILL.md`.
use super::Category;

pub(crate) struct Entry {
    pub(crate) category: Category,
    pub(crate) name: &'static str,
    pub(crate) text: &'static str,
}

impl Entry {
    /// The front matter's `description`, on its line or the indented lines
    /// after a `>` or `|` marker.
    pub(crate) fn description(&self) -> String {
        let mut lines = self.text.lines().skip(1).take_while(|line| *line != "---");
        while let Some(line) = lines.next() {
            let Some(value) = line.strip_prefix("description:") else {
                continue;
            };
            let value = value.trim().trim_matches('"');
            if !value.starts_with(['>', '|']) {
                return value.to_owned();
            }
            return lines
                .take_while(|line| line.starts_with(' '))
                .map(str::trim)
                .collect::<Vec<_>>()
                .join(" ");
        }
        String::new()
    }
}

macro_rules! entries {
    ($($category:ident $name:literal,)*) => {
        &[$(Entry {
            category: Category::$category,
            name: $name,
            text: include_str!(concat!("../../../../skills/library/", $name, "/SKILL.md")),
        }),*]
    };
}

pub(crate) const ENTRIES: &[Entry] = entries![
    Planning "architecture-decision-records",
    Planning "blueprint",
    Planning "search-first",
    Quality "coding-standards",
    Quality "conventional-commit-review",
    Quality "verification-loop",
    Testing "ai-regression-testing",
    Testing "e2e-testing",
    Testing "tdd-workflow",
    Security "security-review",
    Context "context-budget",
    Context "strategic-compact",
    Critique "premortem",
    Critique "redteam",
    Critique "tripwire",
    Onboarding "change-impact",
    Onboarding "codebase-onboarding",
];
