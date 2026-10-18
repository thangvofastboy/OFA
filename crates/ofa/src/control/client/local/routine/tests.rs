use super::*;
use crate::{control::client::exit, ledger::FireOutcome};
use chrono::FixedOffset;

struct Fixture {
    dir: tempfile::TempDir,
    places: Places,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let companies = dir.path().join("companies");
    std::fs::create_dir_all(&companies).unwrap();
    std::fs::write(
        companies.join("shop.toml"),
        "name = \"Shop\"\n[[roles]]\nid = \"lead\"\n[[agents]]\nid = \"ada\"\nrole = \"lead\"\n\n[[routines]]\nname = \"nightly\"\ncron = \"0 2 * * *\"\nenabled = true\ncatch_up = \"once\"\nissue = \"label:ready\"\nmember = \"ada\"\nprompt = \"Triage\"\n\n[[routines]]\nname = \"weekly\"\ncron = \"0 9 * * MON\"\n",
    )
    .unwrap();
    std::fs::write(companies.join("empty.toml"), "").unwrap();
    let places = Places {
        dir: companies,
        state: Some(dir.path().join("company.json")),
    };
    Fixture { dir, places }
}

fn now() -> DateTime<FixedOffset> {
    FixedOffset::east_opt(0)
        .unwrap()
        .with_ymd_and_hms(2026, 10, 19, 18, 0, 0)
        .unwrap()
}

#[test]
fn list_shows_next_and_last_runs() {
    let fixture = fixture();
    let ledger = fixture.dir.path().join("ledger.sqlite3");
    let mut store = Store::open(&ledger).unwrap();
    let fired = now().with_timezone(&Utc) - chrono::TimeDelta::hours(16);
    assert!(
        store
            .claim_routine_fire("shop", "nightly", fired, FireOutcome::Due)
            .unwrap()
    );
    let output = list_at(&fixture.places, Some(&ledger), Some("shop"), &now()).unwrap();
    assert_eq!(output.status, 0);
    let rows = output.json["routines"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["name"], "nightly");
    assert_eq!(rows[0]["catch_up"], "once");
    assert_eq!(rows[0]["issue"], "label:ready");
    assert_eq!(rows[0]["last_outcome"], "due");
    assert_eq!(rows[0]["next_run"], "2026-10-20T02:00:00Z");
    assert_eq!(rows[1]["enabled"], false);
    assert_eq!(rows[1]["next_run"], Value::Null);
    assert_eq!(rows[1]["last_run"], Value::Null);
    let lines: Vec<&str> = output.text.lines().collect();
    assert!(lines[0].starts_with("* nightly"), "{}", lines[0]);
    assert!(
        lines[0].contains("next Tue 2026-10-20 02:00 (in 8 h 0 min)"),
        "{}",
        lines[0]
    );
    assert!(
        lines[0].contains("last 2026-10-19 02:00 (due)"),
        "{}",
        lines[0]
    );
    assert!(lines[1].contains("next off; last never"), "{}", lines[1]);
}

#[test]
fn a_company_without_routines_has_nothing_and_no_ledger_is_fine() {
    let fixture = fixture();
    let output = list_at(&fixture.places, None, Some("empty"), &now()).unwrap();
    assert_eq!(output.status, exit::NOTHING);
    let missing = fixture.dir.path().join("missing.sqlite3");
    let output = list_at(&fixture.places, Some(&missing), Some("shop"), &now()).unwrap();
    assert_eq!(output.json["routines"][0]["last_run"], Value::Null);
    let Err(error) = list_at(&fixture.places, None, Some("ghost"), &now()) else {
        panic!("an unknown company must be refused");
    };
    assert_eq!(crate::control::client::status(&error), exit::NOT_FOUND);
}
