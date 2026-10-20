use crate::orchestrator::{
    Provider, SourceKey,
    linear::{self, Gate, LinearJob},
};
use secrecy::SecretString;

fn key() -> SecretString {
    linear::valid("lin_api_test").expect("a valid key")
}

fn source() -> SourceKey {
    SourceKey {
        provider: Provider::Linear,
        host: "linear.app".into(),
        repository: "ENG".into(),
    }
}

#[test]
fn a_search_runs_without_asking() {
    let job = LinearJob::Search {
        key: key(),
        source: source(),
        text: "login".into(),
        include_closed: false,
    };
    assert!(matches!(linear::request(job, String::new()), Gate::Run(_)));
}

#[test]
fn a_status_change_waits_for_confirmation() {
    let job = LinearJob::SetState {
        key: key(),
        issue_id: "issue-1".into(),
        state_id: "state-1".into(),
    };
    let Gate::Ask(pending) = linear::request(job, "Move ENG-1 to Done".into()) else {
        panic!("a write must be held for confirmation");
    };
    assert_eq!(pending.summary(), "Move ENG-1 to Done");
    // Only `confirm` gives the job back, and it is the same write.
    assert!(matches!(
        linear::confirm(pending),
        LinearJob::SetState { ref issue_id, .. } if issue_id == "issue-1"
    ));
}

#[test]
fn creating_an_issue_waits_for_confirmation() {
    let job = LinearJob::Create {
        key: key(),
        team_id: "team-1".into(),
        title: "Fix login".into(),
        description: None,
    };
    assert!(matches!(
        linear::request(job, "Create Fix login".into()),
        Gate::Ask(_)
    ));
}
