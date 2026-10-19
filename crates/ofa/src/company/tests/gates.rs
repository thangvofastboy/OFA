use super::*;

const GATES: &str = r#"name = "Shop"

[gates]
max_rounds = 4
severity = "medium"
code_review = true

[gates.e2e]
enabled = true
app_url = "http://localhost:3000"
env = ["OPENROUTER_API_KEY"]
pinned_version = "0.4.2"

[repos."~/src/shop"]

[repos."~/src/shop".gates]
code_review = false

[repos."~/src/shop".gates.e2e]
start_command = "npm run dev"
ready_url = "http://127.0.0.1:5173/health"

[repos."~/src/api"]
"#;

fn rule<'a>(company: &'a Company, repo: &str) -> Option<&'a RepoRule> {
    company
        .repos
        .iter()
        .find(|rule| rule.path_or_remote == repo)
}

#[test]
fn gates_default_to_off_with_three_rounds_and_high_severity() {
    let company = parse("name = \"Shop\"\n").unwrap();
    let resolved = gates(&company, None);
    assert!(!resolved.any());
    assert_eq!(resolved.max_rounds, DEFAULT_ROUNDS);
    assert_eq!(resolved.severity, Severity::High);
    assert_eq!(resolved.review_mode, ReviewMode::Api);
}

#[test]
fn a_repository_overrides_only_what_it_names() {
    let company = parse(GATES).unwrap();
    let base = gates(&company, None);
    assert!(base.e2e && base.code_review);
    assert_eq!(base.max_rounds, 4);
    assert_eq!(base.severity, Severity::Medium);
    assert_eq!(base.e2e_setup.env, ["OPENROUTER_API_KEY"]);
    assert_eq!(base.e2e_setup.pinned_version.as_deref(), Some("0.4.2"));
    let shop = gates(&company, rule(&company, "~/src/shop"));
    assert!(shop.e2e && !shop.code_review);
    assert_eq!(shop.max_rounds, 4);
    assert_eq!(
        shop.e2e_setup.app_url.as_deref(),
        Some("http://localhost:3000")
    );
    assert_eq!(shop.e2e_setup.start_command.as_deref(), Some("npm run dev"));
    assert_eq!(
        shop.e2e_setup.ready_url.as_deref(),
        Some("http://127.0.0.1:5173/health")
    );
    assert_eq!(gates(&company, rule(&company, "~/src/api")), base);
}

#[test]
fn bad_gate_settings_are_refused() {
    let bad = [
        "[gates]\nmax_rounds = 0\n",
        "[gates]\nmax_rounds = 11\n",
        "[gates]\nseverity = \"urgent\"\n",
        "[gates]\ne2e = \"yes\"\n",
        "[gates.e2e]\napp_url = \"ftp://host\"\n",
        "[gates.e2e]\nenv = [\"NOT-A-NAME\"]\n",
        "[gates.e2e]\nenv = [\"CI\"]\n",
        "[gates.e2e]\npinned_version = \"latest\"\n",
        "[gates.e2e]\ntypo = 1\n",
        "[gates.code_review]\nmode = \"magic\"\n",
        "[gates]\nunknown = true\n",
    ];
    for text in bad {
        let text = format!("name = \"Shop\"\n{text}");
        assert!(parse(&text).is_err(), "accepted {text:?}");
    }
    assert!(matches!(
        problem("[gates.e2e]\nenv = [\"NOT-A-NAME\"]\n"),
        Problem::UnknownValue { field, .. } if field == "gates.e2e.env"
    ));
}

#[test]
fn gate_edits_keep_the_file_loadable_and_switches_grow_into_tables() {
    let text = "name = \"Shop\"\n# keep me\n[gates]\ne2e = true\n";
    let apply = |text: &str, edit: Edit| {
        edit::edit_text("shop", text, &edit, Path::new("shop.toml")).unwrap()
    };
    let (text, company) = apply(
        text,
        Edit::Gate {
            repo: None,
            field: GateField::AppUrl,
            value: Some("http://localhost:4000".into()),
        },
    );
    assert!(text.contains("# keep me"));
    let resolved = gates(&company, None);
    assert!(resolved.e2e);
    assert_eq!(
        resolved.e2e_setup.app_url.as_deref(),
        Some("http://localhost:4000")
    );
    let (text, company) = apply(
        &text,
        Edit::Gate {
            repo: None,
            field: GateField::E2eEnv,
            value: Some("OPENAI_API_KEY, OPENROUTER_API_KEY".into()),
        },
    );
    assert_eq!(
        gates(&company, None).e2e_setup.env,
        ["OPENAI_API_KEY", "OPENROUTER_API_KEY"]
    );
    let (text, company) = apply(
        &text,
        Edit::Gate {
            repo: None,
            field: GateField::MaxRounds,
            value: Some("5".into()),
        },
    );
    assert_eq!(gates(&company, None).max_rounds, 5);
    let (_, company) = apply(
        &format!("{text}\n[repos.\"~/src/shop\"]\n"),
        Edit::Gate {
            repo: Some("~/src/shop".into()),
            field: GateField::CodeReview,
            value: Some("true".into()),
        },
    );
    assert!(gates(&company, rule(&company, "~/src/shop")).code_review);
    assert!(!gates(&company, None).code_review);
    // A value that would not load never reaches the file.
    let refused = edit::edit_text(
        "shop",
        "name = \"Shop\"\n",
        &Edit::Gate {
            repo: None,
            field: GateField::AppUrl,
            value: Some("not a url".into()),
        },
        Path::new("shop.toml"),
    );
    assert!(matches!(refused, Err(Error::Invalid { .. })));
}

#[test]
fn the_checks_gate_takes_a_switch_or_a_command_table() {
    let company = parse("name = \"S\"\n[gates]\nchecks = true\n").unwrap();
    let resolved = gates(&company, None);
    assert!(resolved.checks && resolved.checks_command.is_none());
    let company = parse(
        "name = \"S\"\n[gates.checks]\nenabled = true\ncommand = \"cargo test\"\n\n[repos.\"~/a\".gates.checks]\ncommand = \"make check\"\n",
    )
    .unwrap();
    assert_eq!(
        gates(&company, None).checks_command.as_deref(),
        Some("cargo test")
    );
    let rule = rule(&company, "~/a");
    let own = gates(&company, rule);
    assert!(own.checks, "the repository keeps the company's switch");
    assert_eq!(own.checks_command.as_deref(), Some("make check"));
    assert!(parse("name = \"S\"\n[gates.checks]\nrun = \"x\"\n").is_err());
}
