//! The `auto` mode: carrying out, unasked, the proposals the company's
//! permission matrix already allows without a confirmation. Anything with
//! an action at `confirm` or `deny`, and every routine dialog, stays in the
//! queue for the user. The proposals then go through the same approval and
//! `policy` path as a click in the panel, so roles, budgets, protected
//! branches, and the review gate still refuse.
use super::{Autopilot, Proposal, decide};
use crate::company::{self, Company, PermissionLevel, RepoRef};
use gpui::App;
use std::path::Path;

/// Approves the waiting proposals of company `slug` that may run unasked,
/// when it is the active company and its mode acts.
pub(super) fn run(slug: &str, cx: &mut App) {
    let company = company::active(cx);
    if company.slug != slug || !super::mode(&company, cx).acts() {
        return;
    }
    let home = crate::config::home().ok();
    let ids: Vec<i64> = cx
        .try_global::<Autopilot>()
        .filter(|autopilot| autopilot.queue.company == slug)
        .map(|autopilot| {
            autopilot
                .queue
                .waiting()
                .filter(|row| !autopilot.deciding.contains(&row.stored.id))
                .filter(|row| {
                    row.proposal
                        .as_ref()
                        .is_some_and(|proposal| unasked(&company, proposal, home.as_deref()))
                })
                .map(|row| row.stored.id)
                .collect()
        })
        .unwrap_or_default();
    if !ids.is_empty() {
        decide::approve(ids, cx);
    }
}

/// Whether every action of `proposal` is `auto` for its repository.
pub(super) fn unasked(company: &Company, proposal: &Proposal, home: Option<&Path>) -> bool {
    let Some(actions) = proposal.actions() else {
        return false;
    };
    let rule = proposal.repo().and_then(|repo| {
        company.repo_rule(
            &RepoRef {
                path: Some(Path::new(repo)),
                remote: None,
            },
            home,
        )
    });
    actions
        .iter()
        .all(|action| company::level(company, rule, *action) == PermissionLevel::Auto)
}
