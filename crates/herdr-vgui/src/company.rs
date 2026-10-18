//! Companies: local profiles that organize agents into an organization
//! chart with roles, budgets, repository rules, and the automatic-permission
//! matrix (docs/multi-agent.md, phase 4).
//!
//! Each company is `<config dir>/herdr/companies/<slug>.toml`, beside
//! `config-gpui.toml`, edited with `toml_edit` so comments survive. With no
//! company configured, or none chosen, the app works for an implicit
//! "Default" company that changes nothing. Later phases enforce what is
//! only data here: `policy` the permission levels and budgets, `routines`
//! and `autopilot` their tables.

mod active;
mod budget;
mod edit;
mod error;
mod fields;
mod load;
mod model;
mod org;
mod permissions;
mod validate;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use active::{Companies, active, all, read_choice, skipped, state_path, write_choice};
pub(crate) use budget::{spend, state as budget_state};
pub(crate) use edit::{BudgetField, Edit, MemberField, RoleFlag, create, delete, edit_file};
pub use error::{Error, Problem, Result};
pub(crate) use load::{directory, file, load_all, load_file};
pub(crate) use model::{
    BudgetPeriod, Company, DEFAULT_SLUG, Member, PushScope, RepoRef, RepoRule, level,
};
pub(crate) use org::rows;
pub(crate) use permissions::{Action, PermissionLevel};
pub(crate) use validate::{slug_for, valid_id};

/// `error` and each of its sources, joined for display.
pub(crate) fn describe(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}
