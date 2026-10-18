use super::*;

const GUARDED: &str = r#"name = "Shop"

[guard]
pre_push = true

[repos."~/src/shop"]
protected = ["main"]

[repos."~/src/api"]
guard = { pre_push = false }
"#;

fn rule<'a>(company: &'a Company, repo: &str) -> Option<&'a RepoRule> {
    company
        .repos
        .iter()
        .find(|rule| rule.path_or_remote == repo)
}

#[test]
fn the_pre_push_guard_is_off_unless_a_file_turns_it_on() {
    let company = parse("name = \"Shop\"\n").unwrap();
    assert!(!pre_push(&company, None));
    let company = parse(GUARDED).unwrap();
    assert!(pre_push(&company, None));
    assert!(pre_push(&company, rule(&company, "~/src/shop")));
    assert!(!pre_push(&company, rule(&company, "~/src/api")));
}

#[test]
fn unknown_guard_keys_and_wrong_types_are_refused() {
    assert!(matches!(
        problem("[guard]\npre_pushh = true\n"),
        Problem::UnknownKey { field } if field == "guard.pre_pushh"
    ));
    assert!(matches!(
        problem("[guard]\npre_push = \"yes\"\n"),
        Problem::Type { .. }
    ));
}

#[test]
fn the_guard_is_switched_per_scope_and_removed() {
    let edit = |text: &str, edit: Edit| {
        edit::edit_text("shop", text, &edit, Path::new("shop.toml")).unwrap()
    };
    let (text, company) = edit(
        GUARDED,
        Edit::PrePush {
            repo: Some("~/src/shop".into()),
            on: Some(false),
        },
    );
    assert!(!pre_push(&company, rule(&company, "~/src/shop")));
    assert!(text.contains("[repos.\"~/src/shop\".guard]") || text.contains("guard"));
    let (text, company) = edit(
        &text,
        Edit::PrePush {
            repo: None,
            on: None,
        },
    );
    assert!(!pre_push(&company, None));
    assert!(!text.contains("pre_push = true"));
}
