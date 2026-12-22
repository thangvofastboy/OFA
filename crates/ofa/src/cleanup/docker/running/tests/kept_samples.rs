//! The activity samples survive what does not show a container gone: a
//! running listing that failed, and a unit dropped for one uninspected
//! member. Only a container no longer listed loses its samples.
use super::classify::tree;
use super::*;

const HOUR_MS: u64 = 3_600_000;

#[test]
fn only_a_container_no_longer_listed_loses_its_samples() {
    let tree = tree();
    let policy = RunningPolicy::default();
    let now = time("2026-12-02T00:00:00Z");
    let saved = tree.paths.samples.as_deref().unwrap();
    let mut first = DockerItems {
        listed: Some(vec![id(1)]),
        running: units(&[container(1, "quiet")]),
        ..DockerItems::default()
    };
    classify_with(&mut first, &policy, &tree.paths, now, Some(HOUR_MS), || {
        false
    });
    assert_eq!(activity::load(saved).entries.len(), 1);

    // The listing failed: nothing is judged and the file stays.
    let mut failed = DockerItems::default();
    classify_with(
        &mut failed,
        &policy,
        &tree.paths,
        now,
        Some(2 * HOUR_MS),
        || false,
    );
    assert!(failed.offered.is_empty());
    assert_eq!(activity::load(saved).entries.len(), 1);

    // Listed, but its unit was dropped: its samples stay.
    let mut dropped = DockerItems {
        listed: Some(vec![id(1)]),
        ..DockerItems::default()
    };
    classify_with(
        &mut dropped,
        &policy,
        &tree.paths,
        now,
        Some(3 * HOUR_MS),
        || false,
    );
    assert_eq!(activity::load(saved).entries.len(), 1);

    // No longer listed: gone.
    let mut gone = DockerItems {
        listed: Some(Vec::new()),
        ..DockerItems::default()
    };
    classify_with(
        &mut gone,
        &policy,
        &tree.paths,
        now,
        Some(4 * HOUR_MS),
        || false,
    );
    assert!(activity::load(saved).entries.is_empty());
}
