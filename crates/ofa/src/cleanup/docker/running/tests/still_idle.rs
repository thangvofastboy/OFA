//! The stop's re-check of Idle. A row offered for another reason as well
//! is not refused by a confirm within a minute of the scan, which is too
//! soon to measure; Idle alone still needs the minute; past it, a busy
//! rate refuses either way, and a quiet one passes.
use super::classify::tree;
use super::*;
use crate::cleanup::docker::activity::{self, Sample};

const NOW: &str = "2026-12-22T00:00:00Z";
const SCAN_MS: u64 = 10 * 3_600_000;

/// Container 1, offered for `why` with the scan's sample taken from the
/// tree's counters at awake time [`SCAN_MS`].
fn offered(paths: &Paths, why: Vec<Why>) -> RunningUnit {
    let counters = activity::counters(&paths.proc, &paths.cgroup, &id(1), 4242).unwrap();
    let then = Sample {
        awake_ms: SCAN_MS,
        counters,
        wall: time(NOW),
    };
    RunningUnit {
        folder: None,
        policy: RunningPolicy::default(),
        samples: vec![(id(1), then)],
        unit: units(&[container(1, "quiet")]).remove(0),
        uptime: None,
        why,
    }
}

fn still(paths: &Paths, offered: &RunningUnit, after_ms: u64) -> bool {
    still_offered(
        offered,
        &offered.unit,
        paths,
        time(NOW),
        Some(SCAN_MS + after_ms),
    )
}

#[test]
fn a_quick_confirm_waives_the_minute_only_beside_another_reason() {
    let tree = tree();
    let paths = &tree.paths;
    let both = offered(paths, vec![Why::Idle, Why::LongRunning]);
    assert!(still(paths, &both, 5_000));
    let alone = offered(paths, vec![Why::Idle]);
    assert!(!still(paths, &alone, 5_000));
    // Past the minute and still quiet, both hold.
    assert!(still(paths, &both, 120_000));
    assert!(still(paths, &alone, 120_000));
}

#[test]
fn a_busy_rate_past_the_minute_refuses_either_way() {
    let tree = tree();
    let paths = &tree.paths;
    let both = offered(paths, vec![Why::Idle, Why::LongRunning]);
    let alone = offered(paths, vec![Why::Idle]);
    let scope = format!("system.slice/docker-{}.scope", id(1));
    std::fs::write(
        paths.cgroup.join(scope).join("cpu.stat"),
        "usage_usec 60001000\n",
    )
    .unwrap();
    assert!(!still(paths, &both, 120_000));
    assert!(!still(paths, &alone, 120_000));
}

#[test]
fn counters_that_went_back_refuse_past_the_minute() {
    let tree = tree();
    let paths = &tree.paths;
    let alone = offered(paths, vec![Why::Idle]);
    let scope = format!("system.slice/docker-{}.scope", id(1));
    std::fs::write(paths.cgroup.join(scope).join("cpu.stat"), "usage_usec 1\n").unwrap();
    assert!(!still(paths, &alone, 120_000));
}
