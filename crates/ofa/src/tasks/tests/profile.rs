use super::*;
use crate::claude_swap;

/// A claude-swap profile in the fixture's home whose session already
/// holds a login.
fn install(fixture: &mut Fixture) -> PathBuf {
    install_named(fixture, "work")
}

/// Profile `name`; tests that read which profiles are busy, a process-wide
/// list, each use their own name.
pub(super) fn install_named(fixture: &mut Fixture, name: &str) -> PathBuf {
    let profiles = claude_swap::profiles_dir(&fixture.home);
    let session = profiles.join(".sessions").join(name);
    std::fs::create_dir_all(&session).unwrap();
    std::fs::write(profiles.join(format!("{name}.json")), "{}").unwrap();
    std::fs::write(
        session.join(".credentials.json"),
        r#"{"claudeAiOauth":{"accessToken":"live"}}"#,
    )
    .unwrap();
    fixture.profiles = Some(fixture.home.clone());
    session
}

#[test]
fn a_claude_agent_starts_under_a_claude_swap_profile() {
    let mut fixture = Fixture::new("");
    let session = install(&mut fixture);
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    let calls = fixture.calls();
    for pane in ["p1", "p2"] {
        let start = calls
            .iter()
            .position(|call| {
                call.starts_with("agent start ") && call.contains(&format!("--pane {pane} "))
            })
            .unwrap();
        assert_eq!(
            calls[start - 1],
            format!(
                "pane run {pane} export CLAUDE_CONFIG_DIR='{}'",
                session.display()
            )
        );
    }
}

#[test]
fn other_ais_start_without_a_profile() {
    let mut fixture = Fixture::new("");
    install(&mut fixture);
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("design", "a")).unwrap();
    assert!(
        !fixture
            .calls()
            .iter()
            .any(|call| call.starts_with("pane run p2 "))
    );
}

#[test]
fn only_an_agent_that_started_holds_its_profile() {
    let mut fixture = Fixture::new("agent start");
    install_named(&mut fixture, "task-launch-fails");
    let refused = fixture
        .with(|env| start(env, &fixture.start_request(limits(3, 12, 2))))
        .unwrap_err();
    assert!(
        matches!(refused, Error::LaunchFailed { id: 1, .. }),
        "{refused:?}"
    );
    assert!(!claude_swap::busy().contains(&"task-launch-fails".to_owned()));

    let mut fixture = Fixture::new("");
    install_named(&mut fixture, "task-launch-starts");
    fixture.root(limits(3, 12, 2));
    assert!(claude_swap::busy().contains(&"task-launch-starts".to_owned()));
}

#[test]
fn a_failed_launch_releases_only_its_own_hold_on_the_profile() {
    let name = "task-launch-releases";
    // An agent started earlier under the same profile still holds it.
    claude_swap::assigned(name);
    let mut fixture = Fixture::new("agent start");
    install_named(&mut fixture, name);
    fixture
        .with(|env| start(env, &fixture.start_request(limits(3, 12, 2))))
        .unwrap_err();
    assert!(claude_swap::busy().contains(&name.to_owned()));
    claude_swap::released(name);
    assert!(!claude_swap::busy().contains(&name.to_owned()));
}

#[test]
fn without_claude_swap_an_agent_starts_on_the_current_account() {
    if std::env::var_os("CLAUDE_SWAP_JS").is_some() {
        return; // this machine points at a real claude-swap
    }
    let mut fixture = Fixture::new("");
    let session = install_named(&mut fixture, "task-no-swap");
    // A profile that never logged in needs claude-swap, which the home lacks.
    std::fs::remove_file(session.join(".credentials.json")).unwrap();
    fixture.root(limits(3, 12, 2));
    assert!(
        !fixture
            .calls()
            .iter()
            .any(|call| call.contains("CLAUDE_CONFIG_DIR"))
    );
}
