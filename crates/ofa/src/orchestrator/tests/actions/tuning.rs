use super::*;
use crate::{
    agent_pick::{Tuned, Work},
    claude_swap,
    company::{Effort, Member, Mode, Setting, Tuning},
};

fn member(tuning: Tuning) -> Member {
    Member {
        host: None,
        id: "ada".into(),
        kind: None,
        model: None,
        name: "Ada".into(),
        persona: None,
        reports_to: None,
        role: "dev".into(),
        tuning,
    }
}

fn tuned(dir: &Path, tuning: Tuning, title: &str) -> Option<Box<Tuned>> {
    Some(Box::new(Tuned {
        home: Some(dir.join("home")),
        installed: vec![AgentKind::Claude],
        member: member(tuning),
        work: Work {
            role: "dev".into(),
            title: title.into(),
            ..Work::default()
        },
    }))
}

/// A claude-swap profile whose session already holds a login, and a skill.
fn install(dir: &Path) {
    let home = dir.join("home");
    let profiles = claude_swap::profiles_dir(&home);
    std::fs::create_dir_all(profiles.join(".sessions/work")).unwrap();
    std::fs::write(profiles.join("work.json"), "{}").unwrap();
    std::fs::write(
        profiles.join(".sessions/work/.credentials.json"),
        r#"{"claudeAiOauth":{"accessToken":"live"}}"#,
    )
    .unwrap();
    let skill = home.join(".claude/skills/security-review");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: security-review\ndescription: Review security of changes\n---\n",
    )
    .unwrap();
}

#[test]
fn an_auto_member_is_started_with_its_picks_under_its_profile() {
    let dir = tempfile::tempdir().unwrap();
    install(dir.path());
    let site = site(dir.path(), "");
    let mut asked = request();
    asked.tuning = tuned(
        dir.path(),
        Tuning {
            mode: Mode::Auto,
            ..Tuning::default()
        },
        "Redesign the security storage",
    );
    act(
        &site,
        &Action::Dispatch(Box::new(asked)),
        &AtomicBool::new(false),
    )
    .unwrap();
    let calls = calls(dir.path());
    let session = claude_swap::profiles_dir(&dir.path().join("home")).join(".sessions/work");
    let export = format!(
        "pane run p9 export CLAUDE_CONFIG_DIR='{}'",
        session.display()
    );
    let start = calls
        .iter()
        .position(|call| call.starts_with("agent start "))
        .unwrap();
    assert_eq!(calls[start - 1], export);
    assert!(
        calls[start].ends_with("--timeout 90000 -- --model opus --effort high"),
        "{}",
        calls[start]
    );
    // The prompt spans lines in the log; its last line is the skills note.
    assert!(calls.last().unwrap().ends_with(
        "Skills to use where they apply to this work: /security-review. \
                 --wait --until working --until blocked --timeout 15000"
    ));
    let run = Store::open(&site.database)
        .unwrap()
        .runs()
        .unwrap()
        .remove(0);
    assert_eq!(run.model.as_deref(), Some("opus"));
}

#[test]
fn a_manual_member_keeps_the_request_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    install(dir.path());
    let site = site(dir.path(), "");
    let mut asked = request();
    asked.tuning = tuned(
        dir.path(),
        Tuning {
            effort: Setting::Fixed(Effort::Low),
            ..Tuning::default()
        },
        "Redesign everything",
    );
    act(
        &site,
        &Action::Dispatch(Box::new(asked)),
        &AtomicBool::new(false),
    )
    .unwrap();
    let calls = calls(dir.path());
    assert!(!calls.iter().any(|call| call.starts_with("pane run")));
    assert!(
        calls
            .iter()
            .any(|call| call.ends_with("--timeout 90000 -- --effort low"))
    );
}

#[test]
fn a_profile_that_does_not_exist_fails_before_anything_is_started() {
    let dir = tempfile::tempdir().unwrap();
    install(dir.path());
    let site = site(dir.path(), "");
    let mut asked = request();
    asked.tuning = tuned(
        dir.path(),
        Tuning {
            profile: Setting::Fixed("ghost".into()),
            ..Tuning::default()
        },
        "Add a form",
    );
    let error = act(
        &site,
        &Action::Dispatch(Box::new(asked)),
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(matches!(
        error,
        Error::ClaudeSwap(claude_swap::Error::NoProfile { .. })
    ));
    assert!(calls(dir.path()).is_empty());
}
