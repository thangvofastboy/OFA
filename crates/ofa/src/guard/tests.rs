use super::*;
use std::{fs, path::Path, process::Command};

mod apply;
mod hook_script;
mod install;
mod push_check;
mod shell_patterns;

/// Runs Git for a fixture, apart from the user's own configuration.
fn git(dir: &Path, args: &[&str]) -> String {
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
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// A repository with one commit and a linked worktree on `agent/work`.
struct Fixture {
    temp: tempfile::TempDir,
    main: PathBuf,
    worktree: PathBuf,
}

fn fixture() -> Fixture {
    let temp = tempfile::tempdir().unwrap();
    let main = temp.path().join("shop");
    fs::create_dir(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    fs::write(main.join("readme"), "shop\n").unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "--no-gpg-sign", "-m", "base"]);
    let worktree = temp.path().join("wt");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/work",
            worktree.to_str().unwrap(),
        ],
    );
    let main = fs::canonicalize(main).unwrap();
    let worktree = fs::canonicalize(worktree).unwrap();
    Fixture {
        temp,
        main,
        worktree,
    }
}

/// Whether the user's own Git configuration sets a hooks path, which the
/// guard rightly refuses to replace; install tests have nothing to prove
/// then.
fn hooks_path_preset(fixture: &Fixture) -> bool {
    let layout = git::layout(&fixture.worktree).unwrap();
    let preset = matches!(git::state(&layout).unwrap(), git::State::Foreign(_));
    if preset {
        eprintln!("skipped: core.hooksPath is set in this machine's Git configuration");
    }
    preset
}

/// A company file turning the guard on for the fixture's repository.
fn company_dir(fixture: &Fixture, pre_push: bool) -> PathBuf {
    let dir = fixture.temp.path().join("companies");
    fs::create_dir_all(&dir).unwrap();
    let text = format!(
        r#"name = "Shop"

[guard]
pre_push = {pre_push}

[repos."{}"]
protected = ["main", "release/*"]

[[roles]]
id = "dev"
name = "Developer"
push = "unprotected"

[[roles]]
id = "lead"
name = "Lead"
push = "any"

[[agents]]
id = "ada"
name = "Ada"
role = "dev"

[[agents]]
id = "bob"
name = "Bob"
role = "lead"
"#,
        fixture.main.display()
    );
    fs::write(dir.join("shop.toml"), text).unwrap();
    dir
}

fn places(companies: PathBuf, ofa: Option<PathBuf>) -> Places {
    Places {
        companies: Some(companies),
        home: None,
        ofa,
    }
}

fn run_ref(member: &str) -> RunRef {
    RunRef {
        company: Some("shop".into()),
        member: Some(member.into()),
        repo: Some(Uuid::nil()),
        run: "r1".into(),
    }
}
