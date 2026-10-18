use super::*;
use crate::ledger::{NewEntry, RunMeta, Subject, TimelineKind, actor};

#[test]
fn the_setting_installs_and_turning_it_off_removes_the_hook() {
    let fixture = fixture();
    if hooks_path_preset(&fixture) {
        return;
    }
    let places = places(company_dir(&fixture, true), Some("/opt/ofa".into()));
    let run = run_ref("ada");
    assert_eq!(
        apply(&fixture.worktree, &run, &places).unwrap(),
        Applied::Installed
    );
    assert_eq!(
        apply(&fixture.worktree, &run, &places).unwrap(),
        Applied::Unchanged
    );
    let layout = git::layout(&fixture.worktree).unwrap();
    let settings = check::read_settings(&layout.managed().join(hook::SETTINGS)).unwrap();
    assert_eq!(settings.member.as_deref(), Some("ada"));
    assert_eq!(settings.scope, "unprotected");
    assert_eq!(settings.protected, ["main", "release/*"]);
    assert_eq!(settings.repo_path, fixture.main);
    let script = fs::read_to_string(layout.managed().join(hook::HOOK)).unwrap();
    assert!(script.contains("ofa='/opt/ofa'"));

    company_dir(&fixture, false);
    assert_eq!(
        apply(&fixture.worktree, &run, &places).unwrap(),
        Applied::Removed
    );
    assert_eq!(git::state(&layout).unwrap(), git::State::Absent);
    assert_eq!(
        apply(&fixture.worktree, &run, &places).unwrap(),
        Applied::Off
    );
}

#[test]
fn a_repository_rule_overrides_the_company_and_the_implicit_company_has_none() {
    let fixture = fixture();
    let dir = company_dir(&fixture, true);
    let text = fs::read_to_string(dir.join("shop.toml")).unwrap().replace(
        "protected = [\"main\", \"release/*\"]",
        "protected = [\"main\"]\nguard = { pre_push = false }",
    );
    fs::write(dir.join("shop.toml"), text).unwrap();
    let places = places(dir, None);
    assert_eq!(
        apply(&fixture.worktree, &run_ref("ada"), &places).unwrap(),
        Applied::Off
    );
    let implicit = RunRef {
        company: None,
        ..run_ref("ada")
    };
    assert_eq!(
        apply(&fixture.worktree, &implicit, &places).unwrap(),
        Applied::Off
    );
}

#[test]
fn status_lists_linked_worktrees_with_their_runs() {
    let fixture = fixture();
    if hooks_path_preset(&fixture) {
        return;
    }
    let places = places(company_dir(&fixture, true), None);
    let ledger = fixture.temp.path().join("ledger.sqlite3");
    let mut store = Store::open(&ledger).unwrap();
    let meta = RunMeta {
        branch: Some("agent/work".into()),
        company: Some("shop".into()),
        member_id: Some("ada".into()),
        worktree: Some(fixture.worktree.to_string_lossy().into_owned()),
        ..RunMeta::default()
    };
    store
        .append(
            &Subject::Run {
                repo: Uuid::nil(),
                run: "r1".into(),
            },
            &NewEntry::now(TimelineKind::Dispatched, actor::USER, serde_json::json!({})),
            Some(&meta),
        )
        .unwrap();
    drop(store);
    let rows = status(&fixture.main, Some(&ledger), &places).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, "absent");
    assert!(rows[0].enabled);
    assert_eq!(rows[0].run.as_deref(), Some("r1"));
    assert_eq!(rows[0].branch.as_deref(), Some("agent/work"));
    pass(&ledger, &places);
    let rows = status(&fixture.worktree, Some(&ledger), &places).unwrap();
    assert_eq!(rows[0].state, "installed");
}
