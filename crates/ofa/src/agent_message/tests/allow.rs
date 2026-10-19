use super::*;
use crate::agent_message::allow::{Allowances, LASTS};
use std::time::{Duration, Instant};

fn message(sender: Option<&str>, to: &str) -> AgentMessage {
    AgentMessage::new(&snapshot(1), sender, to, "hi").unwrap()
}

#[test]
fn an_allowance_covers_one_pair_for_an_hour() {
    let now = Instant::now();
    let mut allowances = Allowances::default();
    let first = message(Some("p1"), "p0");
    assert!(!allowances.permits(&first, now), "nothing allowed yet");
    allowances.grant(&first, now);
    assert!(allowances.permits(&first, now));
    assert!(
        !allowances.permits(&message(Some("p0"), "p1"), now),
        "the other direction is not allowed"
    );
    assert!(
        !allowances.permits(&message(None, "p0"), now),
        "a sender that is no agent is never allowed"
    );
    assert!(allowances.permits(&first, now + LASTS - Duration::from_secs(1)));
    assert!(!allowances.permits(&first, now + LASTS));
}

#[test]
fn a_fast_sender_falls_back_to_the_question() {
    let now = Instant::now();
    let mut allowances = Allowances::default();
    let first = message(Some("p1"), "p0");
    allowances.grant(&first, now);
    let allowed = (0..10).filter(|_| allowances.permits(&first, now)).count();
    assert_eq!(allowed, 6);
    assert!(allowances.permits(&first, now + Duration::from_secs(61)));
}

#[test]
fn revoking_ends_every_allowance() {
    let now = Instant::now();
    let mut allowances = Allowances::default();
    let first = message(Some("p1"), "p0");
    allowances.grant(&first, now);
    allowances.grant(&message(Some("p0"), "p1"), now);
    assert_eq!(allowances.revoke_all(now), 2);
    assert!(!allowances.permits(&first, now));
    assert_eq!(allowances.revoke_all(now), 0);
}

#[test]
fn a_new_boot_does_not_inherit_an_allowance() {
    let now = Instant::now();
    let mut allowances = Allowances::default();
    let first = message(Some("p1"), "p0");
    allowances.grant(&first, now);
    let mut snap = snapshot(1);
    snap.boot_id = "another".into();
    let rebooted = AgentMessage::new(&snap, Some("p1"), "p0", "hi").unwrap();
    assert!(!allowances.permits(&rebooted, now));
}
