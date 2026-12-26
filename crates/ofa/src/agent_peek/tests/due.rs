use super::*;
use crate::agent_peek::due::{BUSY_EVERY, SETTLE};
use herdr_client::protocol::AgentStatus::{self, Blocked, Done, Idle, Unknown, Working};
use std::time::{Duration, Instant};

const NEVER: Duration = Duration::from_secs(3600);
const SOON: Duration = Duration::from_millis(1);

fn read_once(status: AgentStatus, seq: u64, at: Instant) -> Due {
    let mut due = Due::default();
    due.read(status, seq, at);
    due
}

#[test]
fn every_tile_is_read_when_first_seen() {
    for status in [Idle, Working, Blocked, Done, Unknown] {
        assert!(Due::default().is_due(status, 0, Instant::now()));
    }
}

#[test]
fn a_busy_agent_is_read_on_an_interval() {
    let start = Instant::now();
    for status in [Working, Blocked] {
        let due = read_once(status, 1, start);
        assert!(!due.is_due(status, 1, start + BUSY_EVERY - SOON));
        assert!(due.is_due(status, 1, start + BUSY_EVERY));
    }
}

#[test]
fn a_quiet_agent_seen_once_is_left_alone() {
    let start = Instant::now();
    for status in [Idle, Done, Unknown] {
        let due = read_once(status, 1, start);
        assert!(!due.is_due(status, 1, start + NEVER));
        assert!(due.is_due(status, 2, start + SOON));
    }
}

#[test]
fn an_agent_that_stops_is_read_then_once_more() {
    let start = Instant::now();
    for stopped in [Idle, Done] {
        let mut due = read_once(Working, 1, start);
        let changed = start + SOON;
        assert!(due.is_due(stopped, 2, changed));
        due.read(stopped, 2, changed);
        assert!(!due.is_due(stopped, 2, changed + SETTLE - SOON));
        // A read before then does not use the extra one up.
        due.read(stopped, 2, changed + SOON);
        assert!(due.is_due(stopped, 2, changed + SETTLE));
        due.read(stopped, 2, changed + SETTLE);
        assert!(!due.is_due(stopped, 2, start + NEVER));
    }
}

#[test]
fn an_unknown_state_gets_no_extra_read() {
    let start = Instant::now();
    let mut due = read_once(Working, 1, start);
    due.read(Unknown, 2, start + SOON);
    assert!(!due.is_due(Unknown, 2, start + NEVER));
}
