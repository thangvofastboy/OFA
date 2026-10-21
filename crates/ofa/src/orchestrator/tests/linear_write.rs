#![allow(clippy::expect_used)]

use crate::orchestrator::linear;
use secrecy::SecretString;

fn key() -> SecretString {
    linear::valid("lin_api_test").expect("a valid key")
}

const TEAM: &str = r#"{"data":{"teams":{"nodes":[{"id":"team-1","states":{"nodes":[
    {"id":"s1","name":"Todo","type":"unstarted"},
    {"id":"s2","name":"In Progress","type":"started"},
    {"id":"s3","name":"Done","type":"completed"}]}}]}}}"#;

#[test]
fn team_reads_its_id_and_workflow_states() {
    let team = linear::parse_team(TEAM.as_bytes(), 200, "ENG").expect("a team");
    assert_eq!(team.id, "team-1");
    let names: Vec<_> = team.states.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Todo", "In Progress", "Done"]);
}

#[test]
fn unknown_team_is_named_in_the_error() {
    let empty = br#"{"data":{"teams":{"nodes":[]}}}"#;
    let error = linear::parse_team(empty, 200, "NOPE").expect_err("no team");
    assert!(matches!(error, linear::Error::UnknownTeam(ref key) if key == "NOPE"));
}

#[test]
fn a_state_is_chosen_by_kind_and_never_guessed() {
    let team = linear::parse_team(TEAM.as_bytes(), 200, "ENG").expect("a team");
    let done = linear::state_of_kind(&team.states, "completed").expect("a completed state");
    assert_eq!(done.id, "s3");
    let error = linear::state_of_kind(&team.states, "canceled").expect_err("no such kind");
    assert!(matches!(error, linear::Error::NoWorkflowState(ref kind) if kind == "canceled"));
}

#[test]
fn blank_title_is_refused_before_any_request() {
    for title in ["", "   ", "\n\t"] {
        let error = linear::create_issue(&key(), "team-1", title, None).expect_err("blank title");
        assert!(matches!(error, linear::Error::Empty), "{title:?}");
    }
}

#[test]
fn created_issue_reads_identifier_and_url() {
    let reply = br#"{"data":{"issueCreate":{"success":true,"issue":{"identifier":"ENG-9","url":"https://linear.app/x/issue/ENG-9"}}}}"#;
    let created = linear::parse_created(reply, 200).expect("created");
    assert_eq!(created.identifier, "ENG-9");
}

#[test]
fn a_create_that_did_not_succeed_is_an_error() {
    let reply = br#"{"data":{"issueCreate":{"success":false,"issue":null}}}"#;
    assert!(linear::parse_created(reply, 200).is_err());
}

#[test]
fn state_change_succeeds_only_when_linear_says_so() {
    let ok = br#"{"data":{"issueUpdate":{"success":true}}}"#;
    let no = br#"{"data":{"issueUpdate":{"success":false}}}"#;
    assert!(linear::parse_changed(ok, 200).is_ok());
    assert!(linear::parse_changed(no, 200).is_err());
}

#[test]
fn graphql_errors_are_reported_without_the_key() {
    let reply = br#"{"errors":[{"message":"Entity not found"}]}"#;
    let error = linear::parse_changed(reply, 200).expect_err("an error");
    assert!(error.to_string().contains("Entity not found"));
    assert!(!error.to_string().contains("lin_api_test"));
}

#[test]
fn search_covers_closed_issues_only_when_asked() {
    let query = |closed| {
        linear::search_body("ENG", "login", closed)["query"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    assert!(query(false).contains("completed"));
    assert!(!query(true).contains("completed"));
    assert!(query(true).contains("containsIgnoreCase"));
}

#[test]
fn the_earliest_state_of_a_kind_is_chosen() {
    let json = r#"{"data":{"teams":{"nodes":[{"id":"t","states":{"nodes":[
        {"id":"review","name":"In Review","type":"started","position":3.0},
        {"id":"progress","name":"In Progress","type":"started","position":2.0}]}}]}}}"#;
    let team = linear::parse_team(json.as_bytes(), 200, "ENG").expect("a team");
    let state = linear::state_of_kind(&team.states, "started").expect("a started state");
    assert_eq!(state.id, "progress");
}
