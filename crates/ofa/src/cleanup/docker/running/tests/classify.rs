//! Judging the scan's running units and keeping their activity samples.
use super::*;

const HOUR_MS: u64 = 3_600_000;

/// A fake `/proc` and cgroup tree where container 1 runs as PID 4242 with
/// fixed counters, and a state file path beside them.
pub(super) struct Tree {
    pub(super) paths: Paths,
    _temp: tempfile::TempDir,
}

pub(super) fn tree() -> Tree {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let proc = temp.path().join("proc");
    let cgroup = temp.path().join("cgroup");
    let scope = format!("system.slice/docker-{}.scope", id(1));
    std::fs::create_dir_all(proc.join("4242/net")).unwrap();
    std::fs::write(proc.join("4242/cgroup"), format!("0::/{scope}\n")).unwrap();
    std::fs::write(
        proc.join("4242/net/dev"),
        "Inter-| Receive | Transmit\n face |bytes packets|bytes packets\n  \
         eth0: 100 1 0 0 0 0 0 0 100 1 0 0 0 0 0 0\n",
    )
    .unwrap();
    std::fs::create_dir_all(cgroup.join(&scope)).unwrap();
    std::fs::write(cgroup.join(&scope).join("cpu.stat"), "usage_usec 1000\n").unwrap();
    Tree {
        paths: Paths {
            cgroup,
            proc,
            samples: Some(temp.path().join("state/samples.json")),
            ..Paths::default()
        },
        _temp: temp,
    }
}

fn items() -> DockerItems {
    DockerItems {
        listed: Some(vec![id(1)]),
        running: units(&[container(1, "quiet")]),
        ..DockerItems::default()
    }
}

#[test]
fn quiet_across_scans_for_the_idle_hours_is_offered_and_saved() {
    let tree = tree();
    let policy = RunningPolicy::default();
    let now = time("2026-12-02T00:00:00Z");
    let mut found = items();
    classify_with(&mut found, &policy, &tree.paths, now, Some(HOUR_MS), || {
        false
    });
    assert!(found.offered.is_empty(), "the first sighting is never idle");
    let saved = tree.paths.samples.as_deref().unwrap();
    assert_eq!(activity::load(saved).entries.len(), 1);

    let mut found = items();
    let later = Some(HOUR_MS * 26);
    classify_with(&mut found, &policy, &tree.paths, now, later, || false);
    let [offered] = &found.offered[..] else {
        panic!("{:?}", found.offered);
    };
    assert_eq!(offered.why, [Why::Idle]);
    assert_eq!(offered.name(), "quiet");
    assert_eq!(offered.samples.len(), 1);
    assert_eq!(offered.uptime, Some(Duration::from_secs(86_400)));
}

#[test]
fn counters_that_cannot_be_read_now_forget_the_quiet_stretch() {
    let tree = tree();
    let policy = RunningPolicy::default();
    let now = time("2026-12-02T00:00:00Z");
    classify_with(
        &mut items(),
        &policy,
        &tree.paths,
        now,
        Some(HOUR_MS),
        || false,
    );
    // Now no awake time can be read: nothing is idle, and the old samples
    // are dropped rather than kept to count later.
    let mut found = items();
    classify_with(&mut found, &policy, &tree.paths, now, None, || false);
    assert!(found.offered.is_empty());
    let saved = tree.paths.samples.as_deref().unwrap();
    assert!(activity::load(saved).entries.is_empty());
}

#[test]
fn a_cancelled_scan_saves_nothing_and_a_failed_save_fails_nothing() {
    let tree = tree();
    let policy = RunningPolicy::default();
    let now = time("2026-12-02T00:00:00Z");
    classify_with(
        &mut items(),
        &policy,
        &tree.paths,
        now,
        Some(HOUR_MS),
        || true,
    );
    assert!(!tree.paths.samples.as_deref().unwrap().exists());

    // A file where the state directory should be: the save fails.
    let blocked = tree.paths.samples.as_deref().unwrap().parent().unwrap();
    std::fs::write(blocked, "").unwrap();
    let mut db = container(2, "db");
    db.started_at = time("2026-01-01T00:00:00Z");
    let mut found = DockerItems {
        listed: Some(vec![id(2)]),
        running: units(&[db]),
        ..DockerItems::default()
    };
    classify_with(&mut found, &policy, &tree.paths, now, Some(HOUR_MS), || {
        false
    });
    assert_eq!(found.offered.len(), 1, "the scan still offers it");
    assert_eq!(found.offered[0].why, [Why::LongRunning]);
}
