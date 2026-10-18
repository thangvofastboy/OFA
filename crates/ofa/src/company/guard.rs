//! The `[guard]` table: safeguards OFA installs around a run's worktree,
//! for the whole company or one repository over it. Today it holds one
//! switch, `pre_push`, the managed pre-push hook (`crate::guard`); it is off
//! unless a file turns it on.
use super::{
    Problem,
    fields::Fields,
    model::{Company, RepoRule},
};
use toml_edit::TableLike;

/// One `[guard]` table as written: every setting optional, so a
/// repository's table overrides only what it names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct GuardTable {
    pub(crate) pre_push: Option<bool>,
}

/// Whether runs of `company` in the repository `rule` names get the
/// managed pre-push hook: the repository's setting, else the company's,
/// else off.
pub(crate) fn pre_push(company: &Company, rule: Option<&RepoRule>) -> bool {
    rule.and_then(|rule| rule.guard.pre_push)
        .or(company.guard.pre_push)
        .unwrap_or(false)
}

/// Reads a `[guard]` table; `prefix` names it in problems.
pub(super) fn parse(table: &dyn TableLike, prefix: &str) -> Result<GuardTable, Problem> {
    let mut fields = Fields::new(table, prefix);
    let guard = GuardTable {
        pre_push: fields.flag("pre_push")?,
    };
    fields.finish()?;
    Ok(guard)
}
