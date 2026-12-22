//! The Claude profile a task asks for, the tree's allowed list, and the
//! least used profile picked inside it. Profile names are unique per test:
//! the profiles held lately are a process-wide list.
use super::profile::install_named;
use super::*;
use crate::claude_swap;
use crate::ledger::Reason;
use crate::tasks::ProfilePick;

fn listed(names: &[&str]) -> Limits {
    Limits {
        allowed_profiles: names.iter().map(|&name| name.to_owned()).collect(),
        ..limits(3, 12, 2)
    }
}

/// Whether the agent in `pane` was started under the profile whose
/// session is `session`.
fn runs_under(fixture: &Fixture, pane: &str, session: &Path) -> bool {
    let export = format!(
        "pane run {pane} export CLAUDE_CONFIG_DIR='{}'",
        session.display()
    );
    fixture.calls().contains(&export)
}

fn asking(name: &str, request: SpawnRequest) -> SpawnRequest {
    SpawnRequest {
        profile: Some(name.into()),
        ..request
    }
}

fn disable(fixture: &Fixture, names: &[&str]) {
    let file = claude_swap::profiles_dir(&fixture.home).join(".disabled.json");
    std::fs::write(file, serde_json::to_string(names).unwrap()).unwrap();
}

/// The cause a failed launch wraps.
fn cause(error: Error) -> Error {
    match error {
        Error::LaunchFailed { source, .. } => *source,
        other => panic!("not a failed launch: {other:?}"),
    }
}

#[test]
fn the_auto_pick_stays_inside_the_tree_list() {
    let mut fixture = Fixture::new("");
    // Unknown use ranks by name, so the unlisted profile would win.
    install_named(&mut fixture, "pa-a");
    let listed_session = install_named(&mut fixture, "pa-z");
    fixture.root(listed(&["pa-z"]));
    assert!(runs_under(&fixture, "p1", &listed_session));
    assert_eq!(fixture.task(1).launch_profile.as_deref(), Some("pa-z"));
    assert_eq!(fixture.task(1).profile, None);
    // Held by the supervisor, it is still the only one allowed.
    let spawned = fixture.spawn("p1", role("code", "a")).unwrap();
    assert!(runs_under(&fixture, "p2", &listed_session));
    assert_eq!(spawned.profile.as_deref(), Some("pa-z"));
}

#[test]
fn the_auto_pick_skips_profiles_open_agents_run_under() {
    let mut fixture = Fixture::new("");
    let first = install_named(&mut fixture, "pb-a");
    let second = install_named(&mut fixture, "pb-b");
    fixture.root(limits(3, 12, 2));
    assert!(runs_under(&fixture, "p1", &first));
    // A restart forgets the holds; the ledger still knows the supervisor
    // runs under the first.
    claude_swap::released("pb-a");
    fixture.spawn("p1", role("code", "a")).unwrap();
    assert!(runs_under(&fixture, "p2", &second));
    // Every profile is in use: the least used one is shared.
    fixture.spawn("p1", role("code", "b")).unwrap();
    assert!(runs_under(&fixture, "p3", &first));
}

#[test]
fn a_profile_gone_before_its_launch_fails_it_without_a_hold() {
    let mut fixture = Fixture::new("");
    install_named(&mut fixture, "pc-in");
    install_named(&mut fixture, "pc-gone");
    fixture.root(listed(&["pc-in"]));
    let waiting = fixture
        .spawn("p1", asking("pc-gone", role("code", "a")))
        .unwrap();
    assert_eq!(
        (waiting.state, waiting.reason),
        (TaskState::AwaitingApproval, Some(Reason::ProfileNotAllowed))
    );
    std::fs::remove_file(claude_swap::profiles_dir(&fixture.home).join("pc-gone.json")).unwrap();
    let refused = fixture.with(|env| approve(env, 2, None)).unwrap_err();
    assert!(
        matches!(cause(refused), Error::ProfileUnavailable { ref name } if name == "pc-gone"),
        "the asked profile is never swapped for another"
    );
    assert_eq!(state(&fixture, 2), TaskState::Failed);
    assert!(!claude_swap::busy().contains(&"pc-gone".to_owned()));
}

#[test]
fn a_listed_tree_with_no_usable_profile_starts_no_agent() {
    let mut fixture = Fixture::new("");
    install_named(&mut fixture, "pd-off");
    install_named(&mut fixture, "pd-other");
    disable(&fixture, &["pd-off"]);
    let refused = fixture
        .with(|env| start(env, &fixture.start_request(listed(&["pd-off"]))))
        .unwrap_err();
    assert!(
        matches!(cause(refused), Error::NoAllowedProfile { root: 1 }),
        "never the default account when the user limited the accounts"
    );
    assert!(
        !fixture
            .calls()
            .iter()
            .any(|call| call.starts_with("agent start"))
    );
}

#[test]
fn without_any_claude_swap_profile_a_listed_tree_runs_on_the_current_account() {
    let mut fixture = Fixture::new("");
    fixture.profiles = Some(fixture.home.clone());
    fixture.root(listed(&["pe-gone"]));
    assert_eq!(fixture.task(1).launch_profile, None);
    assert!(
        !fixture
            .calls()
            .iter()
            .any(|call| call.contains("CLAUDE_CONFIG_DIR"))
    );
}

#[test]
fn without_claude_swap_an_asked_profile_is_refused_and_an_auto_one_falls_back() {
    if std::env::var_os("CLAUDE_SWAP_JS").is_some() {
        return; // this machine points at a real claude-swap
    }
    let mut fixture = Fixture::new("");
    let session = install_named(&mut fixture, "pf-new");
    // A profile that never logged in needs claude-swap, which the home lacks.
    std::fs::remove_file(session.join(".credentials.json")).unwrap();
    let mut named = fixture.start_request(listed(&["pf-new"]));
    named.profile = Some(ProfilePick::Named("pf-new".into()));
    let refused = fixture.with(|env| start(env, &named)).unwrap_err();
    assert!(
        matches!(
            cause(refused),
            Error::ClaudeSwap(claude_swap::Error::NotInstalled)
        ),
        "an asked profile never runs on another account"
    );
    assert!(!claude_swap::busy().contains(&"pf-new".to_owned()));
    // Picked for it, it starts on the current account, list or not.
    let mut auto = fixture.start_request(listed(&["pf-new"]));
    auto.profile = Some(ProfilePick::Auto);
    fixture.with(|env| start(env, &auto)).unwrap();
    assert_eq!(fixture.task(2).launch_profile, None);
}

#[test]
fn the_supervisor_may_ask_for_a_profile_its_tree_does_not_list() {
    let mut fixture = Fixture::new("");
    install_named(&mut fixture, "pg-sub");
    let own = install_named(&mut fixture, "pg-own");
    let mut request = fixture.start_request(listed(&["pg-sub"]));
    request.profile = Some(ProfilePick::Named("pg-own".into()));
    fixture.with(|env| start(env, &request)).unwrap();
    assert!(runs_under(&fixture, "p1", &own));
    let root = fixture.task(1);
    assert_eq!(
        (root.profile.as_deref(), root.launch_profile.as_deref()),
        (Some("pg-own"), Some("pg-own"))
    );

    request.profile = Some(ProfilePick::Named("pg-nosuch".into()));
    let refused = fixture.with(|env| start(env, &request)).unwrap_err();
    assert!(
        matches!(&refused, Error::UnknownProfile { name, allowed }
            if name == "pg-nosuch" && *allowed == ["pg-sub"]),
        "{refused:?}"
    );
    // Refused before the root was recorded.
    assert!(fixture.store().task(2).unwrap().is_none());
}

#[test]
fn spawn_refuses_an_unknown_or_disabled_profile() {
    let mut fixture = Fixture::new("");
    install_named(&mut fixture, "ph-a");
    install_named(&mut fixture, "ph-off");
    disable(&fixture, &["ph-off"]);
    fixture.root(listed(&["ph-a"]));
    let unknown = fixture
        .spawn("p1", asking("ph-nosuch", role("code", "a")))
        .unwrap_err();
    assert_eq!(
        unknown.to_string(),
        "claude-swap has no profile \"ph-nosuch\"; this tree allows: ph-a"
    );
    let disabled = fixture
        .spawn("p1", asking("ph-off", role("code", "a")))
        .unwrap_err();
    assert!(
        matches!(&disabled, Error::ProfileDisabled { name } if name == "ph-off"),
        "{disabled:?}"
    );
    let named = fixture
        .spawn("p1", asking("ph-a", role("code", "a")))
        .unwrap();
    assert_eq!((named.id, named.warning), (2, None));
    assert_eq!(fixture.task(2).profile.as_deref(), Some("ph-a"));
}

#[test]
fn a_profile_for_another_ai_is_ignored_with_a_warning() {
    let mut fixture = Fixture::new("");
    install_named(&mut fixture, "pi-a");
    fixture.root(limits(3, 12, 2));
    // Even a name claude-swap does not know: it is not checked.
    let spawned = fixture
        .spawn("p1", asking("pi-nosuch", kind("codex", "a")))
        .unwrap();
    assert_eq!(
        spawned.warning.as_deref(),
        Some("--profile applies only to Claude agents on this computer; ignored")
    );
    assert_eq!(spawned.profile, None);
    let task = fixture.task(spawned.id);
    assert_eq!((task.profile, task.launch_profile), (None, None));
}

#[test]
fn a_profile_applies_only_to_claude_on_this_computer() {
    use super::super::profiles::applies;
    assert!(applies("claude", None));
    assert!(!applies("claude", Some("me@box")));
    assert!(!applies("codex", None));
    assert!(!applies("nosuch", None));
}

#[test]
fn approve_as_a_profile_sets_it_and_starts_under_it() {
    let mut fixture = Fixture::new("");
    let allowed = install_named(&mut fixture, "pj-in");
    install_named(&mut fixture, "pj-out");
    fixture.root(listed(&["pj-in"]));
    fixture
        .spawn("p1", asking("pj-out", role("code", "a")))
        .unwrap();
    let approved = fixture
        .with(|env| approve(env, 2, Some(ProfilePick::Named("pj-in".into()))))
        .unwrap();
    assert_eq!(approved.state, TaskState::Running);
    assert_eq!(approved.profile.as_deref(), Some("pj-in"));
    assert!(runs_under(&fixture, "p2", &allowed));
    let task = fixture.task(2);
    assert_eq!(
        (task.profile.as_deref(), task.launch_profile.as_deref()),
        (Some("pj-in"), Some("pj-in"))
    );
}

#[test]
fn a_rerun_copies_the_asked_profile_unless_another_is_picked() {
    let mut fixture = Fixture::new("");
    install_named(&mut fixture, "pk-a");
    install_named(&mut fixture, "pk-b");
    fixture.root(limits(3, 12, 2));
    fixture
        .spawn("p1", asking("pk-b", role("code", "a")))
        .unwrap();
    fixture
        .report(
            "p2",
            ReportRequest {
                status: ReportStatus::Failed,
                ..done("no")
            },
        )
        .unwrap();
    let copied = fixture.with(|env| retry(env, 2, None)).unwrap();
    assert_eq!(fixture.task(copied.id).profile.as_deref(), Some("pk-b"));

    fixture
        .report(
            &copied.pane.unwrap(),
            ReportRequest {
                status: ReportStatus::Failed,
                ..done("no")
            },
        )
        .unwrap();
    let auto = fixture
        .with(|env| retry(env, copied.id, Some(ProfilePick::Auto)))
        .unwrap();
    let task = fixture.task(auto.id);
    assert_eq!(task.profile, None);
    assert!(task.launch_profile.is_some());
}

#[test]
fn a_rerun_as_a_profile_outside_the_list_waits_for_approval() {
    let mut fixture = Fixture::new("");
    install_named(&mut fixture, "pl-in");
    install_named(&mut fixture, "pl-out");
    fixture.root(listed(&["pl-in"]));
    fixture.spawn("p1", role("code", "a")).unwrap();
    fixture
        .report(
            "p2",
            ReportRequest {
                status: ReportStatus::Failed,
                ..done("no")
            },
        )
        .unwrap();
    let rerun = fixture
        .with(|env| retry(env, 2, Some(ProfilePick::Named("pl-out".into()))))
        .unwrap();
    assert_eq!(
        (rerun.state, rerun.reason, rerun.profile.as_deref()),
        (
            TaskState::AwaitingApproval,
            Some(Reason::ProfileNotAllowed),
            Some("pl-out")
        )
    );
}
