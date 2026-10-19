//! Changing a `[gates]` table, the company's or a repository's. The
//! gates' settings live in `[gates.checks]`, `[gates.e2e]` and `[gates.code_review]`; a gate
//! written as a bare switch becomes a table with `enabled` once a setting
//! joins it.
use super::{Misfit, child_table, repo_table};
use toml_edit::{Item, Table, TableLike, value};

/// A gate setting the Settings page changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GateField {
    // keep-sorted start
    AppUrl,
    Checks,
    ChecksCommand,
    CodeReview,
    E2e,
    E2eEnv,
    MaxRounds,
    PinnedVersion,
    ReadyUrl,
    ReviewEnv,
    ReviewMode,
    Severity,
    StartCommand,
    // keep-sorted end
}

impl GateField {
    /// The gate table holding it, `None` for `[gates]` itself, and its key.
    fn place(self) -> (Option<&'static str>, &'static str) {
        match self {
            Self::AppUrl => (Some("e2e"), "app_url"),
            Self::Checks => (Some("checks"), "enabled"),
            Self::ChecksCommand => (Some("checks"), "command"),
            Self::CodeReview => (Some("code_review"), "enabled"),
            Self::E2e => (Some("e2e"), "enabled"),
            Self::E2eEnv => (Some("e2e"), "env"),
            Self::MaxRounds => (None, "max_rounds"),
            Self::PinnedVersion => (Some("e2e"), "pinned_version"),
            Self::ReadyUrl => (Some("e2e"), "ready_url"),
            Self::ReviewEnv => (Some("code_review"), "env"),
            Self::ReviewMode => (Some("code_review"), "mode"),
            Self::Severity => (None, "severity"),
            Self::StartCommand => (Some("e2e"), "start_command"),
        }
    }
}

/// Sets `field` of the company's gates, or of `repo`'s, to `text`; `None`
/// removes it so the setting falls through.
pub(super) fn apply(
    root: &mut Table,
    repo: Option<&str>,
    field: GateField,
    text: Option<&str>,
) -> Result<(), Misfit> {
    let owner = match repo {
        Some(repo) => repo_table(root, repo)?,
        None => root as &mut dyn TableLike,
    };
    let gates = child_table(owner, "gates")?;
    let (section, key) = field.place();
    let table = match section {
        Some(section) => section_table(gates, section)?,
        None => gates,
    };
    let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
        table.remove(key);
        return Ok(());
    };
    let item = match field {
        GateField::Checks | GateField::CodeReview | GateField::E2e => {
            value(text.parse::<bool>().map_err(|_| Misfit)?)
        }
        GateField::MaxRounds => value(text.parse::<i64>().map_err(|_| Misfit)?),
        GateField::E2eEnv | GateField::ReviewEnv => {
            let names: toml_edit::Array = text
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .collect();
            value(names)
        }
        _ => value(text),
    };
    table.insert(key, item);
    Ok(())
}

/// `[gates.<section>]`, made a table when absent or a bare switch.
fn section_table<'a>(
    gates: &'a mut dyn TableLike,
    section: &str,
) -> Result<&'a mut dyn TableLike, Misfit> {
    if let Some(on) = gates.get(section).and_then(Item::as_bool) {
        let mut table = Table::new();
        table.insert("enabled", value(on));
        gates.insert(section, Item::Table(table));
    }
    child_table(gates, section)
}
