//! Changing a `[guard]` table, the company's or a repository's.
use super::{Misfit, child_table, repo_table};
use toml_edit::{Table, TableLike, value};

/// Sets `pre_push` of the company's guard, or of `repo`'s, to `on`; `None`
/// removes it so the setting falls through.
pub(super) fn apply(root: &mut Table, repo: Option<&str>, on: Option<bool>) -> Result<(), Misfit> {
    let owner = match repo {
        Some(repo) => repo_table(root, repo)?,
        None => root as &mut dyn TableLike,
    };
    let guard = child_table(owner, "guard")?;
    match on {
        Some(on) => {
            guard.insert("pre_push", value(on));
        }
        None => {
            guard.remove("pre_push");
        }
    }
    Ok(())
}
