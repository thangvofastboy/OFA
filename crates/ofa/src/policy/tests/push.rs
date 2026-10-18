use super::*;
use crate::{
    company::{Action, PermissionLevel},
    ledger::{Subject, TimelineKind},
};

fn on(branch: &str) -> Context {
    let mut context = context(company());
    context.branch = Some(branch.to_owned());
    context
}

#[test]
fn a_shell_push_follows_the_role_s_push_scope() {
    // The lead pushes unprotected branches only; the developer none.
    let grant = authorize_push(&on("feature"), Some("ada")).unwrap();
    assert!(grant.covers(Intent::PushBranch));
    assert_eq!(grant.actor(), &member("ada"));
    assert_eq!(
        authorize_push(&on("release/2"), Some("ada")),
        Err(Denied::Protected {
            branch: "release/2".into()
        })
    );
    assert_eq!(
        authorize_push(&on("feature"), Some("bob")),
        Err(Denied::RoleLacks {
            member: "bob".into(),
            permission: "push",
        })
    );
    let mut any = company();
    any.roles[0].permissions.push = PushScope::Any;
    let mut context = context(any);
    context.branch = Some("main".into());
    assert!(authorize_push(&context, Some("ada")).is_ok());
}

#[test]
fn a_run_without_a_member_keeps_off_protected_branches() {
    assert!(authorize_push(&on("feature"), None).is_ok());
    assert!(matches!(
        authorize_push(&on("main"), None),
        Err(Denied::Protected { .. })
    ));
    assert!(matches!(
        authorize_push(&on("feature"), Some("ghost")),
        Err(Denied::UnknownRole { .. })
    ));
}

#[test]
fn only_deny_in_the_matrix_stops_a_shell_push() {
    // `confirm`, the default, has no dialog to wait for in a hook.
    let mut confirm = company();
    confirm.permissions = [(Action::PushBranch, PermissionLevel::Confirm)]
        .into_iter()
        .collect();
    let mut context = context(confirm.clone());
    context.branch = Some("feature".into());
    assert!(authorize_push(&context, Some("ada")).is_ok());
    confirm.permissions = [(Action::PushBranch, PermissionLevel::Deny)]
        .into_iter()
        .collect();
    let mut context = context.clone();
    context.company = Arc::new(confirm);
    assert_eq!(
        authorize_push(&context, Some("ada")),
        Err(Denied::Forbidden {
            action: "push_branch"
        })
    );
}

#[test]
fn a_refused_shell_push_is_recorded_with_its_branch() {
    let mut context = on("main");
    context.subject = Some(Subject::Run {
        repo: uuid::Uuid::nil(),
        run: "r1".into(),
    });
    let mut recorded = Vec::new();
    let outcome = check_push_with(&context, Some("ada"), |subject, entry| {
        recorded.push((subject, entry));
    });
    assert!(outcome.is_err());
    let (_, entry) = &recorded[0];
    assert_eq!(entry.kind, TimelineKind::Denied);
    assert_eq!(entry.actor, "member:ada");
    assert_eq!(entry.payload["branch"], "main");
    assert_eq!(entry.payload["via"], "pre-push hook");
    let allowed = check_push_with(&on("feature"), Some("ada"), |_, _| panic!("recorded"));
    assert!(allowed.is_ok());
}
