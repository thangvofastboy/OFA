use super::*;

#[test]
fn a_full_file_parses_into_domain_types() {
    let company = parse(FULL).unwrap();
    assert_eq!(company.slug, "shop");
    assert_eq!(company.name, "Shop");
    assert_eq!(company.goal.as_deref(), Some("Ship a fast storefront"));
    assert!(!company.implicit);
    assert_eq!(company.budgets.soft_usd, Some(50.));
    assert_eq!(company.budgets.hard_usd, Some(100.5));
    assert_eq!(company.budgets.period, BudgetPeriod::Week);
    assert_eq!(company.autopilot.max_concurrent, 3);
    assert_eq!(company.autopilot.ready_labels, ["ready", "agent"]);
    assert_eq!(company.repos.len(), 2);
    assert_eq!(company.repos[0].path_or_remote, "~/src/shop");
    assert_eq!(company.repos[0].protected.len(), 2);
    let lead = company.role("lead").unwrap();
    assert!(lead.permissions.dispatch && lead.permissions.merge);
    assert_eq!(lead.permissions.push, PushScope::Unprotected);
    assert_eq!(lead.permissions.spend_cap_usd, Some(20.));
    let ada = company.member("ada").unwrap();
    assert_eq!(ada.persona, Some("code-reviewer"));
    assert_eq!(ada.kind, Some(crate::teleport::AgentKind::Claude));
    assert_eq!(
        company.member("cy").unwrap().name,
        "cy",
        "the id names a nameless member"
    );
    assert_eq!(company.routines.len(), 1);
    assert!(company.routines[0].enabled);
}

#[test]
fn an_empty_file_is_a_company_named_by_its_slug() {
    let company = parse("").unwrap();
    assert_eq!(company.name, "shop");
    assert!(company.agents.is_empty());
    assert_eq!(company.autopilot, model::AutopilotPolicy::default());
}

#[test]
fn reporting_cycles_are_refused() {
    let text = r#"
[[roles]]
id = "dev"
[[agents]]
id = "a"
role = "dev"
reports_to = "c"
[[agents]]
id = "b"
role = "dev"
reports_to = "a"
[[agents]]
id = "c"
role = "dev"
reports_to = "b"
"#;
    assert!(matches!(problem(text), Problem::ReportingCycle { .. }));
    let own =
        "[[roles]]\nid = \"dev\"\n[[agents]]\nid = \"a\"\nrole = \"dev\"\nreports_to = \"a\"\n";
    assert_eq!(problem(own), Problem::ReportingCycle { member: "a".into() });
}

#[test]
fn unknown_references_are_refused() {
    assert_eq!(
        problem("[[agents]]\nid = \"a\"\nrole = \"ghost\"\n"),
        Problem::UnknownRole {
            member: "a".into(),
            role: "ghost".into()
        }
    );
    let roles = "[[roles]]\nid = \"dev\"\n";
    assert_eq!(
        problem(&format!(
            "{roles}[[agents]]\nid = \"a\"\nrole = \"dev\"\nreports_to = \"zed\"\n"
        )),
        Problem::UnknownManager {
            member: "a".into(),
            manager: "zed".into()
        }
    );
    assert!(matches!(
        problem(&format!(
            "{roles}[[agents]]\nid = \"a\"\nrole = \"dev\"\npersona = \"wizard\"\n"
        )),
        Problem::UnknownPersona { .. }
    ));
    assert!(matches!(
        problem(&format!(
            "{roles}[[agents]]\nid = \"a\"\nrole = \"dev\"\nkind = \"hal\"\n"
        )),
        Problem::UnknownAgent { .. }
    ));
    assert!(matches!(
        problem(&format!(
            "{roles}[[agents]]\nid = \"a\"\nrole = \"dev\"\nmodel = \"--yolo\"\n"
        )),
        Problem::InvalidModel { .. }
    ));
}

#[test]
fn duplicates_bad_ids_and_typos_are_refused() {
    let roles = "[[roles]]\nid = \"dev\"\n";
    let member = "[[agents]]\nid = \"a\"\nrole = \"dev\"\n";
    assert_eq!(
        problem(&format!("{roles}{member}{member}")),
        Problem::DuplicateMember { member: "a".into() }
    );
    assert_eq!(
        problem(&format!("{roles}{roles}")),
        Problem::DuplicateRole { role: "dev".into() }
    );
    assert!(matches!(
        problem("[[roles]]\nid = \"Not Safe\"\n"),
        Problem::InvalidId { .. }
    ));
    assert_eq!(
        problem("nmae = \"Typo\"\n"),
        Problem::UnknownKey {
            field: "nmae".into()
        }
    );
    assert_eq!(
        problem("[permissions]\nlaunch_missiles = \"auto\"\n"),
        Problem::UnknownAction {
            permission: "permissions.launch_missiles".into()
        }
    );
    assert!(matches!(
        problem("[permissions]\nmerge = \"sometimes\"\n"),
        Problem::UnknownValue { .. }
    ));
    assert!(matches!(
        problem("[budgets]\nsoft_usd = -1\n"),
        Problem::Amount { .. }
    ));
    assert_eq!(
        problem("[budgets]\nsoft_usd = 10\nhard_usd = 5\n"),
        Problem::SoftAboveHard
    );
    assert!(matches!(problem("name = 3\n"), Problem::Type { .. }));
}

#[test]
fn unsafe_or_reserved_slugs_are_refused() {
    for slug in ["default", "../etc", "Shop", "", "-x", "a b"] {
        assert!(
            matches!(
                load::parse_text(slug, "", Path::new("x.toml")),
                Err(Error::Invalid {
                    problem: Problem::InvalidId { .. },
                    ..
                })
            ),
            "{slug:?}"
        );
    }
    assert!(valid_id("shop-2"));
}

#[test]
fn files_are_read_bounded_and_listed_by_slug() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("b.toml"), "name = \"B\"\n").unwrap();
    std::fs::write(dir.path().join("a.toml"), "name = \"A\"\n").unwrap();
    std::fs::write(dir.path().join("broken.toml"), "name = [\n").unwrap();
    std::fs::write(dir.path().join("notes.txt"), "ignored").unwrap();
    let big = dir.path().join("big.toml");
    std::fs::write(&big, vec![b'#'; load::MAX_FILE as usize + 1]).unwrap();
    let listing = load_all(dir.path());
    let slugs: Vec<&str> = listing.companies.iter().map(|c| c.slug.as_str()).collect();
    assert_eq!(slugs, ["a", "b"]);
    assert_eq!(listing.skipped.len(), 2);
    assert!(matches!(load_file(&big), Err(Error::TooLarge { .. })));
    assert!(load_all(&dir.path().join("missing")).companies.is_empty());
}
