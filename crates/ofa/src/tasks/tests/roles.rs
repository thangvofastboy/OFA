use super::*;
use crate::company::Effort;
use std::collections::BTreeMap;

fn table() -> BTreeMap<String, String> {
    crate::config::Tasks::default().roles()
}

#[test]
fn a_role_resolves_to_its_kind_and_model() {
    let plan = resolve(&table(), Some("plan"), None, None, None).unwrap();
    assert_eq!(
        plan,
        Agent {
            effort: None,
            kind: AgentKind::Claude,
            model: Some("opus".into()),
            role: Some("plan".into()),
        }
    );
    let design = resolve(&table(), Some("design"), None, None, None).unwrap();
    assert_eq!((design.kind, design.model), (AgentKind::Codex, None));
}

#[test]
fn overrides_win_and_another_kind_drops_the_role_model() {
    let roles = table();
    let model = resolve(&roles, Some("code"), None, Some("haiku"), Some("high")).unwrap();
    assert_eq!(model.model.as_deref(), Some("haiku"));
    assert_eq!(model.effort, Some(Effort::High));
    let same = resolve(&roles, Some("plan"), Some("claude"), None, None).unwrap();
    assert_eq!(same.model.as_deref(), Some("opus"));
    let other = resolve(&roles, Some("plan"), Some("codex"), None, None).unwrap();
    assert_eq!((other.kind, other.model), (AgentKind::Codex, None));
    assert_eq!(other.role.as_deref(), Some("plan"));
    let bare = resolve(&roles, None, Some("gemini"), None, None).unwrap();
    assert_eq!((bare.kind, bare.role), (AgentKind::Gemini, None));
}

#[test]
fn bad_requests_are_refused_by_variant() {
    let mut roles = table();
    roles.insert("broken".into(), "nobody:opus".into());
    roles.insert("Upper".into(), "claude".into());
    let refused =
        |role, kind, model, effort| resolve(&roles, role, kind, model, effort).unwrap_err();
    assert!(matches!(refused(None, None, None, None), Error::NoAgent));
    assert!(
        matches!(refused(Some("ops"), None, None, None), Error::UnknownRole(role) if role == "ops")
    );
    assert!(matches!(
        refused(Some("Upper"), None, None, None),
        Error::InvalidRole(role) if role == "Upper"
    ));
    assert!(matches!(
        refused(Some("../x"), None, None, None),
        Error::InvalidRole(_)
    ));
    assert!(matches!(
        refused(Some("broken"), None, None, None),
        Error::Role { role, agent } if role == "broken" && agent == "nobody:opus"
    ));
    assert!(matches!(refused(None, Some("vim"), None, None), Error::Kind(kind) if kind == "vim"));
    assert!(matches!(
        refused(Some("code"), None, Some("--yolo"), None),
        Error::InvalidModel(_)
    ));
    assert!(matches!(
        refused(Some("code"), None, None, Some("huge")),
        Error::Effort(_)
    ));
}

#[test]
fn default_limits_allow_the_role_table_kinds() {
    let limits = default_limits(&crate::config::Tasks::default());
    assert_eq!(
        (limits.max_running, limits.max_total, limits.max_depth),
        (3, 12, 2)
    );
    assert_eq!(limits.allowed_kinds, ["claude", "codex"]);
    assert_eq!(limits.budget_micro_usd, None);
    let config = crate::config::Tasks {
        max_running: Some(1),
        roles: BTreeMap::from([("design".into(), "gemini".into())]),
        ..crate::config::Tasks::default()
    };
    let limits = default_limits(&config);
    assert_eq!(limits.max_running, 1);
    assert_eq!(limits.allowed_kinds, ["claude", "gemini"]);
    let config = crate::config::Tasks {
        allowed_kinds: Some(vec!["codex".into()]),
        ..crate::config::Tasks::default()
    };
    assert_eq!(default_limits(&config).allowed_kinds, ["codex"]);
}

#[test]
fn a_requested_kind_matches_whatever_its_case() {
    let agent = resolve(&table(), None, Some("Codex"), None, None).unwrap();
    assert_eq!(agent.kind, AgentKind::Codex);
}
