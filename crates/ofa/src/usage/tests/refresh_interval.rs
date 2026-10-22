use super::*;
use crate::usage::{Host, Message, Usage};
use std::{collections::HashSet, time::Instant};

fn minutes(count: u64) -> Duration {
    Duration::from_secs(count * 60)
}

#[test]
fn the_default_is_five_minutes() {
    assert_eq!(UsageConfig::default().refresh(), minutes(5));
    let parsed: UsageConfig = toml::from_str("show = true").unwrap();
    assert_eq!(parsed.refresh(), minutes(5));
}

#[test]
fn the_interval_is_read_from_the_file_and_kept_in_range() {
    let from = |text: &str| toml::from_str::<UsageConfig>(text).unwrap().refresh();
    assert_eq!(from("refresh_minutes = 15"), minutes(15));
    assert_eq!(
        from("refresh_minutes = 0"),
        minutes(1),
        "never faster than 1"
    );
    assert_eq!(
        from("refresh_minutes = 600"),
        minutes(120),
        "never slower than 120"
    );
}

#[test]
fn a_read_comes_due_after_the_chosen_interval() {
    let now = Instant::now();
    let mut usage = Usage::default();
    let config = UsageConfig {
        refresh_minutes: 30,
        ..UsageConfig::default()
    };
    usage.poll(Some(Host::Local), &config, &HashSet::new(), 0, false, now);
    begin(&mut usage, &Host::Local, now);
    usage.apply(Message::Done(Host::Local, Ok(())), now);
    assert_eq!(usage.current().unwrap().due, Some(now + minutes(30)));
    // A failed read is retried sooner than the chosen interval.
    begin(&mut usage, &Host::Local, now);
    usage.apply(
        Message::Done(Host::Local, Err(Error::UsageUnreachable)),
        now,
    );
    assert_eq!(
        usage.current().unwrap().due,
        Some(now + super::super::ERROR_BACKOFF)
    );
}

#[test]
fn a_rate_limited_read_waits_at_least_as_long_as_the_interval() {
    let config = UsageConfig {
        refresh_minutes: 120,
        ..UsageConfig::default()
    };
    let now = Instant::now();
    let mut usage = Usage::default();
    usage.poll(Some(Host::Local), &config, &HashSet::new(), 0, false, now);
    begin(&mut usage, &Host::Local, now);
    usage.apply(
        Message::Reading(
            Host::Local,
            provider("claude"),
            Err(Error::UsageRateLimited),
        ),
        now,
    );
    usage.apply(Message::Done(Host::Local, Ok(())), now);
    assert_eq!(usage.current().unwrap().due, Some(now + minutes(120)));
}
