use super::*;
use crate::usage::{Access, Host, Message, Usage, access};
use std::time::Instant;

#[test]
fn a_denied_prompt_is_reported_for_its_grant_to_be_dropped() {
    let now = Instant::now();
    let cursor = provider("cursor");
    let mut usage = Usage::default();
    begin(&mut usage, &Host::Local, now);
    usage.apply(
        Message::Reading(Host::Local, cursor, Err(Error::UsageKeychainAccess)),
        now,
    );
    let entry = usage.current().unwrap();
    assert_eq!(entry.readings[0].access, Some(Access::Needed));
    assert_eq!(
        entry.headline(None).len(),
        1,
        "a sign-in waiting on Keychain access gets a status bar segment to open"
    );
    assert!(usage.take_denied().is_empty());

    usage.apply(
        Message::Reading(Host::Local, cursor, Err(Error::UsageKeychainDenied)),
        now,
    );
    assert_eq!(
        usage.current().unwrap().readings[0].access,
        Some(Access::Denied)
    );
    assert_eq!(usage.take_denied(), [cursor]);
    assert!(usage.take_denied().is_empty());
}

#[test]
fn allowing_reads_at_once_and_forgets_refusals_once() {
    let now = Instant::now();
    let cursor = provider("cursor");
    let mut usage = Usage::default();
    begin(&mut usage, &Host::Local, now);
    usage.apply(Message::Done(Host::Local, Ok(())), now);
    // Unlike Refresh, Allow is not spaced: macOS should ask right away.
    usage.allow(cursor, now + Duration::from_secs(1));
    assert_eq!(
        usage.current().unwrap().due,
        Some(now + Duration::from_secs(1))
    );
    assert!(usage.retry.contains(&cursor));
}

#[test]
fn saved_grants_keep_only_known_providers() {
    let granted = access::parse_saved(r#"{"providers":["cursor","no-such-provider"]}"#).unwrap();
    assert_eq!(granted.len(), 1);
    assert!(granted.contains(&provider("cursor")));
}
