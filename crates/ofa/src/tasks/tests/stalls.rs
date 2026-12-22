//! A `herdr` call the watcher makes gives up once silent for
//! [`STALL`](crate::tasks::report::STALL), so a stalled host cannot hold a pass near
//! the gap bound that restarts grace timers.
use super::*;
use crate::tasks::report::STALL;
use crate::tasks::watch::Watcher;
use herdr_client::protocol::AgentStatus::Idle;

/// Holds every `herdr` call starting with `prefix` at the fake's gate,
/// which is never opened.
fn stall(fixture: &Fixture, prefix: &str) {
    std::fs::write(fixture.home.join("gate"), prefix).unwrap();
}

#[test]
fn a_stalled_notice_gives_up_and_stays_owed() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("design", "Design it")).unwrap();
    fixture.report("p2", done("designed")).unwrap();
    stall(&fixture, "agent prompt");
    let started = Instant::now();
    fixture.tick(&mut Watcher::default(), &agents(&[("p1", Idle)]), started);
    // The fake's gate lets go after 10 s, when the notice would go through.
    let took = started.elapsed();
    assert!(took < STALL * 4, "{took:?}");
    assert!(!fixture.task(2).notice_delivered);
}

#[test]
fn a_stalled_stop_gives_up_without_keys() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "lead")).unwrap();
    fixture.spawn("p2", kind("claude", "helper")).unwrap();
    stall(&fixture, "agent get");
    let started = Instant::now();
    let cancel = ReportRequest {
        cancel_children: true,
        ..done("enough")
    };
    fixture.report("p2", cancel).unwrap();
    let took = started.elapsed();
    assert!(took < STALL * 4, "{took:?}");
    assert_eq!(state(&fixture, 3), TaskState::Cancelled);
    assert!(
        !fixture
            .calls()
            .iter()
            .any(|call| call.starts_with("agent send-keys p3"))
    );
}
