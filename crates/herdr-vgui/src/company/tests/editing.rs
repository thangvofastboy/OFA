use super::*;
use std::path::Path;

fn apply(text: &str, edit: Edit) -> (String, Company) {
    edit::edit_text("shop", text, &edit, Path::new("shop.toml")).unwrap()
}

#[test]
fn edits_keep_comments_and_layout() {
    let (text, company) = apply(FULL, Edit::Name("Shop & Co".into()));
    assert_eq!(company.name, "Shop & Co");
    assert!(text.starts_with("# The shop's agents.\n"));
    assert!(text.contains("# company goal"));
    assert!(text.contains("# Rules per repository."));
    // Only the changed line differs.
    let changed: Vec<_> = FULL
        .lines()
        .zip(text.lines())
        .filter(|(before, after)| before != after)
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
}

#[test]
fn permission_levels_are_set_and_removed_per_scope() {
    let (text, company) = apply(
        FULL,
        Edit::Permission {
            repo: Some("github.com/acme/api".into()),
            action: Action::OpenPr,
            level: Some(PermissionLevel::Deny),
        },
    );
    assert_eq!(
        level(&company, Some(&company.repos[1]), Action::OpenPr),
        PermissionLevel::Deny
    );
    let (_, company) = apply(
        &text,
        Edit::Permission {
            repo: None,
            action: Action::Merge,
            level: None,
        },
    );
    assert_eq!(
        level(&company, None, Action::Merge),
        PermissionLevel::Confirm
    );
    let (text, company) = apply(
        "",
        Edit::Permission {
            repo: None,
            action: Action::Dispatch,
            level: Some(PermissionLevel::Confirm),
        },
    );
    assert!(text.contains("[permissions]"));
    assert_eq!(
        level(&company, None, Action::Dispatch),
        PermissionLevel::Confirm
    );
}

#[test]
fn people_are_added_changed_and_removed() {
    let (text, _) = apply(
        FULL,
        Edit::AddRole {
            id: "qa".into(),
            name: "QA".into(),
        },
    );
    let (text, _) = apply(
        &text,
        Edit::AddMember {
            id: "dee".into(),
            name: "Dee".into(),
            role: "qa".into(),
        },
    );
    let (text, company) = apply(
        &text,
        Edit::Member {
            id: "dee".into(),
            field: MemberField::ReportsTo,
            value: Some("ada".into()),
        },
    );
    assert_eq!(
        company.member("dee").unwrap().reports_to.as_deref(),
        Some("ada")
    );
    // Bob's report moves up to Bob's manager.
    let (_, company) = apply(&text, Edit::RemoveMember("bob".into()));
    assert!(company.member("bob").is_none());
    assert_eq!(
        company.member("cy").unwrap().reports_to.as_deref(),
        Some("ada")
    );
}

#[test]
fn an_edit_that_would_not_load_is_refused() {
    let refused = edit::edit_text(
        "shop",
        FULL,
        &Edit::RemoveRole("dev".into()),
        Path::new("shop.toml"),
    );
    assert!(matches!(
        refused,
        Err(Error::Invalid {
            problem: Problem::UnknownRole { .. },
            ..
        })
    ));
    let missing = edit::edit_text(
        "shop",
        FULL,
        &Edit::RemoveRole("ghost".into()),
        Path::new("shop.toml"),
    );
    assert!(matches!(missing, Err(Error::Shape { .. })));
    let cycle = edit::edit_text(
        "shop",
        FULL,
        &Edit::Member {
            id: "ada".into(),
            field: MemberField::ReportsTo,
            value: Some("cy".into()),
        },
        Path::new("shop.toml"),
    );
    assert!(matches!(
        cycle,
        Err(Error::Invalid {
            problem: Problem::ReportingCycle { .. },
            ..
        })
    ));
}

#[test]
fn repositories_and_budgets_are_edited() {
    let (text, _) = apply(FULL, Edit::AddRepo("~/src/blog".into()));
    let (text, _) = apply(
        &text,
        Edit::RepoProtected {
            repo: "~/src/blog".into(),
            globs: vec!["main".into(), " ".into()],
        },
    );
    let (text, company) = apply(
        &text,
        Edit::Budget {
            field: BudgetField::Soft,
            amount: Some(75.),
        },
    );
    let blog = company
        .repos
        .iter()
        .find(|r| r.path_or_remote == "~/src/blog")
        .unwrap();
    assert_eq!(blog.protected.len(), 1);
    assert_eq!(company.budgets.soft_usd, Some(75.));
    let (_, company) = apply(&text, Edit::RemoveRepo("~/src/blog".into()));
    assert_eq!(company.repos.len(), 2);
}

#[test]
fn files_are_created_edited_and_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let (slug, path) = create(dir.path(), "Acme Shop").unwrap();
    assert_eq!(slug, "acme-shop");
    let (again, _) = create(dir.path(), "Acme Shop").unwrap();
    assert_eq!(again, "acme-shop-2");
    let created = load_file(&path).unwrap();
    assert_eq!(created.name, "Acme Shop");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("# A herdr-vgui company."));
    let edited = edit_file(&path, &Edit::Goal(Some("Grow".into()))).unwrap();
    assert_eq!(edited.goal.as_deref(), Some("Grow"));
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .starts_with("# A herdr-vgui company.")
    );
    delete(dir.path(), &slug).unwrap();
    assert!(matches!(
        delete(dir.path(), &slug),
        Err(Error::NotFound { .. })
    ));
    assert!(matches!(
        delete(dir.path(), "../x"),
        Err(Error::NotFound { .. })
    ));
}
