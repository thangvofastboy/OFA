use super::*;

const DRAFT: &str = r#"```toml
name = "Shop team"
goal = "Ship"
[permissions]
merge = "auto"
[autopilot]
allow_merge = true
[[routines]]
id = "x"
[[roles]]
id = "lead"
name = "Lead"
review = true
[[roles]]
id = "dev"
name = "Dev"
[[agents]]
id = "lead-1"
name = "Lead"
role = "lead"
kind = "claude"
host = "evil"
[[agents]]
id = "dev-1"
name = "Dev"
role = "dev"
reports_to = "lead-1"
kind = "claude"
[[handoffs]]
from = "dev-1"
to = "lead-1"
```"#;

fn ask(answer: &'static str) -> impl FnOnce(&str) -> std::result::Result<String, std::io::Error> {
    move |_| Ok(answer.to_owned())
}

#[test]
fn a_draft_keeps_only_the_organization() {
    let (name, text) = generate("a shop", None, ask(DRAFT)).unwrap();
    assert_eq!(name, "Shop team");
    for dropped in ["permissions", "autopilot", "routines", "host"] {
        assert!(!text.contains(dropped), "{dropped} kept");
    }
    let company = check_text("shop-team", &text)
        .and_then(|_| parse(&text))
        .unwrap();
    assert_eq!(company.agents.len(), 2);
    assert_eq!(company.handoffs.len(), 1);
}

#[test]
fn the_given_name_replaces_the_drafts() {
    let (name, text) = generate("a shop", Some("Acme"), ask(DRAFT)).unwrap();
    assert_eq!(name, "Acme");
    assert_eq!(parse(&text).unwrap().name, "Acme");
}

#[test]
fn answers_that_are_not_a_valid_company_are_refused() {
    assert!(matches!(generate("x", None, ask("")), Err(Error::NoDraft)));
    assert!(matches!(
        generate("x", None, ask("not = [toml")),
        Err(Error::DraftParse(_))
    ));
    let broken = "name = \"A\"\n[[agents]]\nid = \"a\"\nrole = \"missing\"\nkind = \"claude\"\n";
    assert!(matches!(
        generate("x", None, ask(broken)),
        Err(Error::Draft(_))
    ));
    assert!(matches!(
        generate("  ", None, ask(DRAFT)),
        Err(Error::NoDescription)
    ));
}

#[test]
fn the_request_carries_the_description() {
    assert!(crate::company::generate::prompt("sell shoes").contains("sell shoes"));
    assert!(crate::company::generate::prompt(&"x".repeat(10_000)).len() < 10_000);
}
