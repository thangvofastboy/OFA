#![allow(clippy::unwrap_used)]
use super::*;
use crate::ledger::{Query, TimelineKind};
use std::{fs, process::Command};
use uuid::Uuid;

fn git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}");
}

/// A repository with no linked worktree, a company protecting `main`, and
/// a hook's settings for member `ada`, whose role pushes unprotected
/// branches only.
fn fixture() -> (
    tempfile::TempDir,
    std::path::PathBuf,
    Places,
    std::path::PathBuf,
) {
    let temp = tempfile::tempdir().unwrap();
    let main = temp.path().join("shop");
    fs::create_dir(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    let companies = temp.path().join("companies");
    fs::create_dir(&companies).unwrap();
    fs::write(
        companies.join("shop.toml"),
        format!(
            "name = \"Shop\"\n[repos.\"{}\"]\nprotected = [\"main\"]\n[[roles]]\nid = \"dev\"\npush = \"unprotected\"\n[[agents]]\nid = \"ada\"\nrole = \"dev\"\n",
            main.display()
        ),
    )
    .unwrap();
    let config = temp.path().join("guard.json");
    let settings = guard::hook::Settings {
        version: guard::hook::Settings::VERSION,
        company: "shop".into(),
        member: Some("ada".into()),
        repo: Uuid::nil(),
        repo_path: main.clone(),
        repo_remote: None,
        run: "r1".into(),
        protected: vec!["main".into()],
        scope: "unprotected".into(),
    };
    fs::write(&config, serde_json::to_string(&settings).unwrap()).unwrap();
    let places = Places {
        companies: Some(companies),
        home: None,
        ofa: None,
    };
    (temp, main, places, config)
}

#[test]
fn a_push_to_a_protected_branch_is_refused_and_recorded() {
    let (temp, _, places, config) = fixture();
    let ledger = temp.path().join("ledger.sqlite3");
    let refused = check_push(
        &config,
        "refs/heads/w 1 refs/heads/main 0\n",
        Some(&ledger),
        &places,
    );
    let Err(crate::Error::Guard(guard::Error::Refused { refusals })) = refused else {
        panic!("not refused");
    };
    assert_eq!(refusals[0].branch, "main");
    let entries = Store::open_read(&ledger)
        .unwrap()
        .unwrap()
        .timeline(&Query {
            repo: Some(Uuid::nil()),
            run: "r1".into(),
            after: None,
            limit: 10,
        })
        .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].kind, TimelineKind::Denied);
    assert_eq!(entries[0].payload["branch"], "main");

    let allowed = check_push(
        &config,
        "refs/heads/w 1 refs/heads/feature 0\n",
        Some(&ledger),
        &places,
    )
    .unwrap();
    assert_eq!(allowed.status, 0);
    assert!(allowed.text.is_empty());
    assert_eq!(allowed.json["allowed"], true);
}

#[test]
fn too_many_refs_and_a_missing_config_are_refused() {
    let (temp, _, places, config) = fixture();
    let many = "refs/heads/a 1 refs/heads/x 0\n".repeat(check::MAX_REFS + 1);
    assert!(matches!(
        check_push(&config, &many, None, &places),
        Err(crate::Error::Guard(guard::Error::TooManyRefs { .. }))
    ));
    assert!(matches!(
        check_push(&temp.path().join("gone.json"), "", None, &places),
        Err(crate::Error::Guard(guard::Error::ReadSettings { .. }))
    ));
}

#[test]
fn status_without_linked_worktrees_exits_4() {
    let (_temp, main, places, _) = fixture();
    let output = status(&main, None, &places).unwrap();
    assert_eq!(output.status, 4);
    assert_eq!(output.json["worktrees"], serde_json::json!([]));
}
