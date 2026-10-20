#![allow(clippy::expect_used)]

use super::*;
use crate::orchestrator::linear;
use secrecy::{ExposeSecret, SecretString};

fn source() -> SourceKey {
    SourceKey {
        provider: Provider::Linear,
        host: "linear.app".into(),
        repository: "ENG".into(),
    }
}

fn node(identifier: &str, state: &str, priority: u8) -> String {
    format!(
        r#"{{"identifier":"{identifier}","title":"T {identifier}","description":"d","url":"https://linear.app/x/issue/{identifier}","priority":{priority},"createdAt":"2026-10-01T00:00:00.000Z","updatedAt":"2026-10-02T00:00:00.000Z","state":{{"type":"{state}"}},"labels":{{"nodes":[{{"name":"bug"}}]}},"creator":{{"name":"Ada"}},"parent":{{"identifier":"ENG-1"}},"inverseRelations":{{"nodes":[{{"type":"blocks","issue":{{"identifier":"ENG-2"}}}},{{"type":"related","issue":{{"identifier":"ENG-3"}}}}]}}}}"#
    )
}

fn page(nodes: &[String], next: Option<&str>) -> Vec<u8> {
    let cursor = next.map_or("null".to_owned(), |cursor| format!("\"{cursor}\""));
    format!(
        r#"{{"data":{{"issues":{{"pageInfo":{{"hasNextPage":{},"endCursor":{cursor}}},"nodes":[{}]}}}}}}"#,
        next.is_some(),
        nodes.join(",")
    )
    .into_bytes()
}

fn read(state: &str, priority: u8) -> Item {
    let bytes = page(&[node("ENG-7", state, priority)], None);
    let mut once = Some(linear::parse(&bytes, 200).unwrap());
    linear::full(&source(), &mut |_| Ok(once.take().unwrap()))
        .unwrap()
        .items
        .remove(0)
}

#[test]
fn an_issue_becomes_an_item_with_the_lists_words() {
    let item = read("started", 2);
    assert_eq!(item.identifier, "ENG-7");
    assert_eq!(item.key.native_id, "ENG-7");
    assert_eq!(item.state, "in_progress");
    assert_eq!(item.priority, Some(1), "high is P1");
    assert_eq!(item.author.as_deref(), Some("Ada"));
    assert_eq!(item.labels, ["bug"]);
    assert_eq!(item.parent_id.as_deref(), Some("ENG-1"));
    assert_eq!(item.blocked_by, ["ENG-2"], "only `blocks` relations");
    assert!(item.pull_request.is_none());
}

#[test]
fn states_and_priorities_map_to_the_lists_words() {
    assert_eq!(read("backlog", 0).state, "open");
    assert_eq!(read("unstarted", 0).state, "open");
    assert_eq!(read("completed", 0).state, "closed");
    assert_eq!(read("canceled", 0).state, "closed");
    assert_eq!(read("started", 1).priority, Some(0), "urgent is P0");
    assert_eq!(read("started", 0).priority, None, "no priority");
}

#[test]
fn pages_are_followed_by_cursor_until_the_last() {
    let mut pages = vec![
        page(&[node("ENG-1", "unstarted", 0)], Some("c1")),
        page(&[node("ENG-2", "unstarted", 0)], None),
    ]
    .into_iter();
    let mut cursors = Vec::new();
    let listing = linear::full(&source(), &mut |after| {
        cursors.push(after);
        Ok(linear::parse(&pages.next().unwrap(), 200).unwrap())
    })
    .unwrap();
    assert_eq!(listing.items.len(), 2);
    assert!(listing.complete);
    assert_eq!(cursors, [None, Some("c1".to_owned())]);
}

#[test]
fn a_listing_past_the_cap_is_marked_incomplete() {
    let nodes: Vec<String> = (0..100)
        .map(|n| node(&format!("ENG-{n}"), "unstarted", 0))
        .collect();
    let listing = linear::full(&source(), &mut |_| {
        Ok(linear::parse(&page(&nodes, Some("more")), 200).unwrap())
    })
    .unwrap();
    assert!(!listing.complete);
    assert!(listing.items.len() >= linear::MAX_OPEN);
}

#[test]
fn graphql_errors_and_bad_replies_are_typed() {
    let error = linear::parse(br#"{"errors":[{"message":"Team not found"}]}"#, 200);
    assert!(matches!(error, Err(linear::Error::Graphql(text)) if text == "Team not found"));
    assert!(matches!(
        linear::parse(b"<html>", 200),
        Err(linear::Error::Json(_))
    ));
    assert!(matches!(
        linear::parse(b"<html>", 502),
        Err(linear::Error::Status(502))
    ));
    assert!(linear::Error::MissingKey.needs_user());
    assert!(linear::Error::Authentication.needs_user());
    assert!(!linear::Error::RateLimit.needs_user());
}

#[test]
fn only_a_visible_ascii_key_is_used_and_oauth_tokens_get_bearer() {
    assert!(linear::valid("").is_none());
    assert!(linear::valid("bad key").is_none());
    assert!(linear::valid("lin_api_abc123").is_some());
    let header = |key: &str| {
        let key: SecretString = key.into();
        linear::authorization(&key).unwrap()
    };
    assert_eq!(header("lin_api_abc").to_str().unwrap(), "lin_api_abc");
    assert_eq!(
        header("lin_oauth_abc").to_str().unwrap(),
        "Bearer lin_oauth_abc"
    );
    assert!(header("lin_api_abc").is_sensitive());
}

#[test]
fn linear_has_its_own_provider_word_and_stand_in() {
    assert_eq!("linear".parse::<Provider>().unwrap(), Provider::Linear);
    assert_eq!(Provider::Linear.as_str(), "linear");
    let key = ItemKey {
        source: source(),
        native_id: "ENG-9".into(),
    };
    assert_eq!(Item::stand_in(key.clone()).identifier, "ENG-9");
    assert_eq!(key.canonical().parse::<ItemKey>().unwrap(), key);
}

#[test]
fn environment_key_wins_over_stored_key() {
    let stored = linear::valid("stored-key");
    let resolved = linear::resolve_key_from(Some("env-key".into()), stored);
    assert_eq!(resolved.expect("key").expose_secret(), "env-key");
}

#[test]
fn stored_key_is_used_when_environment_is_blank() {
    let resolved = linear::resolve_key_from(Some("  ".into()), linear::valid("stored-key"));
    assert_eq!(resolved.expect("key").expose_secret(), "stored-key");
}

#[test]
fn padded_environment_key_is_trimmed_before_use() {
    let resolved = linear::resolve_key_from(Some(" env-key\n".into()), None);
    assert_eq!(resolved.expect("key").expose_secret(), "env-key");
}
