//! The Linear issue filter from `[linear]`: which assignees and states the
//! listing asks Linear for. It is built as data and sent as a GraphQL variable,
//! never spliced into the query text. An empty list omits its clause, so it
//! filters nothing; GraphQL's `in: []` would match nothing.

use crate::config::linear::Linear;
use serde_json::{Value, json};
use std::sync::Mutex;

/// The filter the listing uses, set from the config and read by each sync.
static ACTIVE: Mutex<Option<Linear>> = Mutex::new(None);

/// Makes `linear` the filter every later Linear listing uses.
pub(crate) fn set(linear: &Linear) {
    if let Ok(mut active) = ACTIVE.lock() {
        *active = Some(linear.clone());
    }
}

pub(crate) fn current() -> Linear {
    ACTIVE
        .lock()
        .ok()
        .and_then(|active| active.clone())
        .unwrap_or_default()
}

/// The `IssueFilter` for a team's listing. With no statuses chosen, the
/// listing keeps Linear's open issues; with statuses chosen, exactly those
/// states, so a chosen "Done" is not hidden by the open-only rule.
pub(crate) fn issue_filter(team: &str, linear: &Linear) -> Value {
    let mut filter = json!({ "team": { "key": { "eq": team } } });
    if !linear.assignees.is_empty() {
        filter["assignee"] = json!({ "email": { "in": linear.assignees } });
    }
    if linear.statuses.is_empty() {
        filter["state"] = json!({ "type": { "nin": ["completed", "canceled"] } });
    } else {
        filter["state"] = json!({ "name": { "in": linear.statuses } });
    }
    filter
}

#[cfg(test)]
mod tests;
