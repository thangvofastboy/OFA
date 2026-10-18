use super::*;
use crate::control::client::{exit, status};

struct Fixture {
    _dir: tempfile::TempDir,
    places: Places,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let companies = dir.path().join("companies");
    std::fs::create_dir_all(&companies).unwrap();
    std::fs::write(
        companies.join("shop.toml"),
        "name = \"Shop\"\ngoal = \"Sell\"\n[[roles]]\nid = \"lead\"\nname = \"Lead\"\n[[roles]]\nid = \"dev\"\n[[agents]]\nid = \"ada\"\nname = \"Ada\"\nrole = \"lead\"\n[[agents]]\nid = \"bob\"\nname = \"Bob\"\nrole = \"dev\"\nreports_to = \"ada\"\nkind = \"codex\"\n",
    )
    .unwrap();
    std::fs::write(companies.join("empty.toml"), "").unwrap();
    std::fs::write(companies.join("bad.toml"), "nmae = 1\n").unwrap();
    let places = Places {
        dir: companies,
        state: Some(dir.path().join("state").join("company.json")),
    };
    Fixture { _dir: dir, places }
}

#[test]
fn list_marks_the_default_until_one_is_chosen() {
    let fixture = fixture();
    let output = company_at(&CompanyCommand::List, &fixture.places).unwrap();
    assert_eq!(output.json["active"], DEFAULT_SLUG);
    let slugs: Vec<&str> = output.json["companies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["slug"].as_str().unwrap())
        .collect();
    assert_eq!(slugs, [DEFAULT_SLUG, "empty", "shop"]);
    assert_eq!(output.json["skipped"].as_array().unwrap().len(), 1);
    assert!(output.text.contains("* default"));
    assert!(output.text.contains("! "));
}

#[test]
fn use_saves_the_choice_and_show_follows_it() {
    let fixture = fixture();
    let output = company_at(&CompanyCommand::Use("shop".into()), &fixture.places).unwrap();
    assert_eq!(output.json["active"], "shop");
    assert_eq!(fixture.places.choice().as_deref(), Some("shop"));
    let shown = company_at(&CompanyCommand::Show(None), &fixture.places).unwrap();
    assert_eq!(shown.json["slug"], "shop");
    assert_eq!(shown.json["goal"], "Sell");
    assert_eq!(shown.json["permissions"]["merge"], "confirm");
    assert_eq!(shown.json["permissions"]["dispatch"], "auto");
    assert!(shown.text.contains("Role lead (Lead)"));
    let listed = company_at(&CompanyCommand::List, &fixture.places).unwrap();
    assert_eq!(listed.json["active"], "shop");
    company_at(&CompanyCommand::Use(DEFAULT_SLUG.into()), &fixture.places).unwrap();
    assert_eq!(fixture.places.choice(), None);
}

#[test]
fn unknown_or_invalid_companies_are_refused() {
    let fixture = fixture();
    for slug in ["ghost", "../etc/passwd"] {
        let Err(error) = company_at(&CompanyCommand::Use(slug.into()), &fixture.places) else {
            panic!("{slug} must be refused");
        };
        assert_eq!(status(&error), exit::NOT_FOUND);
    }
    let Err(error) = company_at(&CompanyCommand::Show(Some("bad".into())), &fixture.places) else {
        panic!("an invalid file must be refused");
    };
    assert!(matches!(
        error,
        crate::Error::Company(company::Error::Invalid { .. })
    ));
    assert_eq!(fixture.places.choice(), None, "nothing was chosen");
}

#[test]
fn org_indents_members_under_their_managers() {
    let fixture = fixture();
    let output = org_at(&OrgCommand::List(Some("shop".into())), &fixture.places).unwrap();
    assert_eq!(output.status, 0);
    assert_eq!(output.text, "Ada (ada) [Lead]\n  Bob (bob) [dev] codex");
    assert_eq!(output.json["members"][1]["depth"], 1);
    assert_eq!(output.json["members"][1]["reports_to"], "ada");
    let empty = org_at(&OrgCommand::List(Some("empty".into())), &fixture.places).unwrap();
    assert_eq!(empty.status, exit::NOTHING);
    let implicit = org_at(&OrgCommand::List(None), &fixture.places).unwrap();
    assert_eq!(implicit.json["company"], DEFAULT_SLUG);
}
