use super::*;
use crate::{
    ledger::{Subject, TimelineKind},
    policy::Denied,
};
use std::sync::Arc;

fn settings(fixture: &Fixture, member: Option<&str>) -> hook::Settings {
    hook::Settings {
        version: hook::Settings::VERSION,
        company: "shop".into(),
        member: member.map(str::to_owned),
        repo: Uuid::nil(),
        repo_path: fixture.main.clone(),
        repo_remote: None,
        run: "r1".into(),
        protected: vec!["main".into(), "release/*".into()],
        scope: "unprotected".into(),
    }
}

fn shop(fixture: &Fixture) -> Arc<Company> {
    let dir = company_dir(fixture, true);
    Arc::new(company::load_file(&dir.join("shop.toml")).unwrap())
}

#[test]
fn ref_lines_name_each_pushed_branch_once() {
    let input = "refs/heads/a 1 refs/heads/main 0\n\
                 refs/tags/v1 2 refs/tags/v1 0\n\
                 (delete) 0 refs/heads/old 3\n\
                 refs/heads/b 4 refs/heads/main 0\n\
                 garbage\n";
    assert_eq!(check::branches(input).unwrap(), ["main", "old"]);
    let many = "refs/heads/a 1 refs/heads/x 0\n".repeat(check::MAX_REFS + 1);
    assert!(check::branches(&many).is_none());
}

#[test]
fn protected_branches_need_a_role_that_pushes_any_branch() {
    let fixture = fixture();
    let company = shop(&fixture);
    let branches = [
        "main".to_owned(),
        "feature".to_owned(),
        "release/2".to_owned(),
    ];
    let mut recorded = Vec::new();
    let refusals = check::check(
        &settings(&fixture, Some("ada")),
        Some(company.clone()),
        None,
        &branches,
        |subject, entry| recorded.push((subject, entry)),
    );
    let refused: Vec<&str> = refusals.iter().map(|r| r.branch.as_str()).collect();
    assert_eq!(refused, ["main", "release/2"]);
    assert!(matches!(&refusals[0].denied, Denied::Protected { branch } if branch == "main"));
    assert_eq!(recorded.len(), 2);
    let (subject, entry) = &recorded[0];
    assert_eq!(
        *subject,
        Subject::Run {
            repo: Uuid::nil(),
            run: "r1".into()
        }
    );
    assert_eq!(entry.kind, TimelineKind::Denied);
    assert_eq!(entry.actor, "member:ada");
    assert_eq!(entry.payload["intent"], "push_branch");
    assert_eq!(entry.payload["branch"], "main");

    let lead = check::check(
        &settings(&fixture, Some("bob")),
        Some(company.clone()),
        None,
        &branches,
        |_, _| panic!("nothing is refused"),
    );
    assert!(lead.is_empty());
    let nobody = check::check(
        &settings(&fixture, None),
        Some(company),
        None,
        &branches,
        |_, _| {},
    );
    assert_eq!(nobody.len(), 2);
}

#[test]
fn an_unknown_member_and_a_denied_level_refuse_every_branch() {
    let fixture = fixture();
    let company = shop(&fixture);
    let refusals = check::check(
        &settings(&fixture, Some("ghost")),
        Some(company.clone()),
        None,
        &["feature".to_owned()],
        |_, _| {},
    );
    assert!(matches!(refusals[0].denied, Denied::UnknownMember { .. }));
    let mut denying = (*company).clone();
    denying.permissions = [(company::Action::PushBranch, company::PermissionLevel::Deny)]
        .into_iter()
        .collect();
    let refusals = check::check(
        &settings(&fixture, Some("bob")),
        Some(Arc::new(denying)),
        None,
        &["feature".to_owned()],
        |_, _| {},
    );
    assert!(matches!(refusals[0].denied, Denied::Forbidden { .. }));
}

#[test]
fn without_the_company_file_the_written_patterns_decide() {
    let fixture = fixture();
    let mut recorded = 0;
    let branches = ["main".to_owned(), "feature".to_owned()];
    let refusals = check::check(
        &settings(&fixture, Some("ada")),
        None,
        None,
        &branches,
        |_, entry| {
            assert_eq!(entry.kind, TimelineKind::Denied);
            recorded += 1;
        },
    );
    assert_eq!(refusals.len(), 1);
    assert_eq!(recorded, 1);
    let mut none = settings(&fixture, Some("ada"));
    none.scope = "none".into();
    let refusals = check::check(&none, None, None, &branches, |_, _| {});
    assert!(matches!(refusals[1].denied, Denied::RoleLacks { .. }));
}

#[test]
fn settings_are_read_bounded_and_strictly() {
    let fixture = fixture();
    let path = fixture.temp.path().join("guard.json");
    let written = settings(&fixture, Some("ada"));
    fs::write(&path, serde_json::to_string(&written).unwrap()).unwrap();
    assert_eq!(check::read_settings(&path).unwrap(), written);
    fs::write(&path, "{").unwrap();
    assert!(matches!(
        check::read_settings(&path),
        Err(Error::Settings { .. })
    ));
    assert!(matches!(
        check::read_settings(&fixture.temp.path().join("missing")),
        Err(Error::ReadSettings { .. })
    ));
}
