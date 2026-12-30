//! Companies: local profiles that organize agents into an organization
//! chart with roles, budgets, repository rules, and the automatic-permission
//! matrix (docs/multi-agent.md, phase 4).
//!
//! Each company is `<config dir>/herdr/companies/<slug>.toml`, beside
//! `config-gpui.toml`, edited with `toml_edit` so comments survive. With no
//! company configured, or none chosen, the app works for an implicit
//! "Default" company that changes nothing. `policy` enforces the permission
//! levels, roles, and budgets; `routines` acts on the routines and
//! `autopilot` plans from the `[autopilot]` policy.

mod active;
mod activity;
mod alerts;
mod assistant;
mod budget;
mod edit;
mod error;
mod fields;
mod gates;
mod generate;
mod guard;
mod load;
mod model;
mod org;
mod permissions;
mod show_work;
mod spend;
mod templates;
mod tuning;
mod validate;
mod workflow;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use active::{
    Companies, active, all, read_choice, skipped, state_path, tracker_rules, write_choice,
};
pub(crate) use activity::{Activity, MemberActivity, activity};
pub(crate) use alerts::{
    Needing, TAG as ALERT_TAG, branch_of as alert_branch, install as install_alerts, needing,
    tag as alert_tag, workspaces as live_workspaces,
};
#[cfg(test)]
pub(crate) use assistant::AssistantPolicy;
pub(crate) use assistant::DEFAULT_MODEL as DEFAULT_ASSISTANT_MODEL;
pub(crate) use budget::{
    BudgetState, current_oldest_open_period_start, current_period_start, state as budget_state,
};
#[cfg(test)]
pub(crate) use budget::{oldest_open_period_start, period_start};
pub(crate) use edit::{
    AutopilotField, BudgetField, Edit, GateField, MemberField, RoleFlag, RoutineField, create,
    create_from, delete, edit_file,
};
pub use error::{Error, Problem, Result};
#[cfg(test)]
pub(crate) use gates::{DEFAULT_ROUNDS, GateTable};
pub(crate) use gates::{
    E2eSetup, Gates, MAX_ROUNDS, ReviewMode, Severity, gates, valid_env_name, valid_version,
};
pub(crate) use generate::generate;
pub(crate) use guard::pre_push;
pub(crate) use load::{MAX_LABELS, directory, file, load_all, load_file};
pub(crate) use model::Permissions;
#[cfg(test)]
pub(crate) use model::{BranchGlob, Budgets, DispatchTemplate, Handoff, Role};
pub(crate) use model::{
    BudgetPeriod, CatchUp, Company, DEFAULT_SLUG, MAX_CONCURRENT, MAX_SNOOZE_MINUTES, Member,
    MergeMethod, PushScope, RepoRef, RepoRule, Routine, RoutineAction, expand, is_path, level,
};
pub(crate) use org::rows;
pub(crate) use permissions::{Action, PermissionLevel};
pub(crate) use show_work::show_work;
pub(crate) use spend::{Spend, capped_members, member_spend, run_spend, spend};
pub(crate) use templates::{TEMPLATES, Template};
pub(crate) use tuning::{AUTO, Effort, Mode, Setting, Tuning, valid_name};
pub(crate) use validate::{slug_for, valid_id};
pub(crate) use workflow::{Card, STEPS as WORKFLOW_STEPS, Stage, board};

/// Whether `text` is a valid company file for `slug`, as one read from a
/// file would be.
pub(crate) fn check_text(slug: &str, text: &str) -> Result<()> {
    load::parse_text(slug, text, std::path::Path::new(slug)).map(drop)
}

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
