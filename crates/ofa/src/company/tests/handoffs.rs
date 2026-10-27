use super::*;

fn text(edges: &str) -> String {
    format!(
        "name = \"S\"\n[[roles]]\nid = \"dev\"\n[[agents]]\nid = \"a\"\nrole = \"dev\"\n[[agents]]\nid = \"b\"\nrole = \"dev\"\n{edges}"
    )
}

#[test]
fn handoff_edges_are_read_and_checked() {
    let company = parse(&text("[[handoffs]]\nfrom = \"a\"\nto = \"b\"\n")).unwrap();
    assert_eq!(
        company.handoffs,
        [Handoff {
            from: "a".into(),
            to: "b".into()
        }]
    );
    for bad in [
        "[[handoffs]]\nfrom = \"a\"\nto = \"a\"\n",
        "[[handoffs]]\nfrom = \"a\"\nto = \"zed\"\n",
        "[[handoffs]]\nfrom = \"a\"\nto = \"b\"\n[[handoffs]]\nfrom = \"a\"\nto = \"b\"\n",
        "[[handoffs]]\nfrom = \"a\"\n",
    ] {
        assert!(parse(&text(bad)).is_err(), "{bad}");
    }
}

#[test]
fn a_repository_rule_may_name_a_linear_team() {
    let team = |value: &str| {
        parse(&format!(
            "name = \"S\"\n[repos.\"~/a\"]\nlinear_team = \"{value}\"\n"
        ))
    };
    let company = team(" eng ").unwrap();
    assert_eq!(company.repos[0].linear_team.as_deref(), Some("ENG"));
    for bad in ["E N", "ENG-1", "waytoolongforateamkey"] {
        assert!(team(bad).is_err(), "{bad:?}");
    }
    let none = parse("name = \"S\"\n[repos.\"~/a\"]\n").unwrap();
    assert_eq!(none.repos[0].linear_team, None);
}

fn apply_edit(text: &str, edit: Edit) -> (String, Company) {
    edit::edit_text("s", text, &edit, Path::new("s.toml")).unwrap()
}

#[test]
fn handoff_and_linear_edits_round_trip_and_member_removal_drops_edges() {
    let base = text("[repos.\"~/a\"]\n");
    let (added, company) = apply_edit(
        &base,
        Edit::AddHandoff {
            from: "a".into(),
            to: "b".into(),
        },
    );
    assert_eq!(company.handoffs.len(), 1);
    let (linear, company) = apply_edit(
        &added,
        Edit::RepoLinear {
            repo: "~/a".into(),
            team: Some("eng".into()),
        },
    );
    assert!(linear.contains("linear_team"));
    assert_eq!(company.repos[0].linear_team.as_deref(), Some("ENG"));
    let (cleared, company) = apply_edit(
        &linear,
        Edit::RepoLinear {
            repo: "~/a".into(),
            team: None,
        },
    );
    assert!(!cleared.contains("linear_team") && company.repos[0].linear_team.is_none());
    let (without, company) = apply_edit(&added, Edit::RemoveMember("b".into()));
    assert!(company.handoffs.is_empty(), "{without}");
    let (removed, company) = apply_edit(
        &added,
        Edit::RemoveHandoff {
            from: "a".into(),
            to: "b".into(),
        },
    );
    assert!(company.handoffs.is_empty() && !removed.contains("handoffs"));
}

#[test]
fn a_repository_rule_that_still_names_a_jira_project_loads() {
    let company = parse("name = \"S\"\n[repos.\"~/a\"]\njira_project = \"ENG\"\n").unwrap();
    assert_eq!(company.repos.len(), 1);
}
