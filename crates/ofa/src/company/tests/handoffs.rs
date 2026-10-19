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
