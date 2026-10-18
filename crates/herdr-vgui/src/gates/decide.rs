//! What the permission matrix and the policy say about a gate's step.
//! The matrix's level comes first: `confirm` waits for the user even when
//! the user started the loop, because the step itself was not clicked.
//! Otherwise [`policy::check`] decides, recording a denial in the timeline.
use super::Decision;
use crate::{
    company::{self, PermissionLevel, RepoRef},
    policy::{self, Actor, Denied, Intent},
};

/// The decision on `intent` by `actor` in `context`.
pub(crate) fn decide(context: &policy::Context, actor: &Actor, intent: Intent) -> Decision {
    decide_with(context, actor, intent, policy::check)
}

/// [`decide`] with `check` standing in for [`policy::check`].
pub(crate) fn decide_with(
    context: &policy::Context,
    actor: &Actor,
    intent: Intent,
    check: impl FnOnce(&policy::Context, &Actor, Intent) -> Result<policy::Grant, Denied>,
) -> Decision {
    let company = &*context.company;
    let repo = RepoRef {
        path: context.repo_path.as_deref(),
        remote: context.repo_remote.as_deref(),
    };
    let rule = company.repo_rule(&repo, context.home.as_deref());
    let level = intent
        .action()
        .map(|action| company::level(company, rule, action));
    if level == Some(PermissionLevel::Confirm) {
        return Decision::Confirm;
    }
    match check(context, actor, intent) {
        Ok(_) => Decision::Allow,
        Err(Denied::NeedsConfirmation { .. }) => Decision::Confirm,
        Err(denied) => Decision::Deny(denied.to_string()),
    }
}
