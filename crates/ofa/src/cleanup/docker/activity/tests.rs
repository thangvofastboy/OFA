#![allow(clippy::unwrap_used)]
use super::*;

const ID: &str = "abababababababababababababababababababababababababababababababab";

fn time(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn started() -> DateTime<Utc> {
    time("2026-12-01T00:00:00Z")
}

/// A sample `awake` seconds after boot with these counters.
fn at(awake: u64, cpu_usec: u64, net_bytes: u64) -> Sample {
    Sample {
        awake_ms: awake * 1000,
        counters: Counters {
            cpu_usec,
            net_bytes,
        },
        wall: time("2026-12-22T00:00:00Z"),
    }
}

const HOUR: u64 = 3600;

/// A fake `/proc` and `/sys/fs/cgroup` for one container.
struct Tree {
    _temp: tempfile::TempDir,
    cgroup: PathBuf,
    proc: PathBuf,
}

fn tree(cgroup_file: &str, cpu_stat: &str, net_dev: &str) -> Tree {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let proc = temp.path().join("proc");
    let cgroup = temp.path().join("cgroup");
    std::fs::create_dir_all(proc.join("42/net")).unwrap();
    std::fs::write(proc.join("42/cgroup"), cgroup_file).unwrap();
    std::fs::write(proc.join("42/net/dev"), net_dev).unwrap();
    let scope = cgroup.join(format!("system.slice/docker-{ID}.scope"));
    std::fs::create_dir_all(&scope).unwrap();
    std::fs::write(scope.join("cpu.stat"), cpu_stat).unwrap();
    Tree {
        _temp: temp,
        cgroup,
        proc,
    }
}

const NET_DEV: &str = "\
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo: 9000      10    0    0    0     0          0         0     9000      10    0    0    0     0       0          0
  eth0: 1000      10    0    0    0     0          0         0      200      10    0    0    0     0       0          0
  eth1:   30       1    0    0    0     0          0         0        4       1    0    0    0     0       0          0
";

const CPU_STAT: &str = "usage_usec 123456\nuser_usec 100000\nsystem_usec 23456\n";

fn v2() -> String {
    format!("0::/system.slice/docker-{ID}.scope\n")
}

#[test]
fn counters_read_cpu_and_network_but_not_lo() {
    let tree = tree(&v2(), CPU_STAT, NET_DEV);
    assert_eq!(
        counters(&tree.proc, &tree.cgroup, ID, 42),
        Some(Counters {
            cpu_usec: 123_456,
            net_bytes: 1000 + 200 + 30 + 4,
        })
    );
}

#[test]
fn a_cgroup_that_is_not_the_containers_gives_unknown() {
    let other = "cd".repeat(32);
    for cgroup in [
        // Another container's PID, or a reused one.
        format!("0::/system.slice/docker-{other}.scope\n"),
        // cgroup v1, and hybrid.
        format!("12:cpu,cpuacct:/docker/{ID}\n"),
        format!("12:cpu,cpuacct:/docker/{ID}\n0::/system.slice/docker-{ID}.scope\n"),
        // A short id, a relative or escaping path, nothing.
        "0::/system.slice/docker-abab.scope\n".to_owned(),
        format!("0::system.slice/docker-{ID}.scope\n"),
        format!("0::/system.slice/../docker-{ID}.scope\n"),
        String::new(),
    ] {
        let tree = tree(&cgroup, CPU_STAT, NET_DEV);
        assert_eq!(
            counters(&tree.proc, &tree.cgroup, ID, 42),
            None,
            "{cgroup:?}"
        );
    }
}

#[test]
fn counters_that_do_not_read_give_unknown() {
    for (cpu, net) in [
        ("user_usec 5\n", NET_DEV),
        ("usage_usec lots\n", NET_DEV),
        (CPU_STAT, "garbage"),
        (CPU_STAT, "Inter-|\n face |\n  eth0: 1 2\n"),
    ] {
        let tree = tree(&v2(), cpu, net);
        assert_eq!(
            counters(&tree.proc, &tree.cgroup, ID, 42),
            None,
            "{cpu:?} {net:?}"
        );
    }
    let tree = tree(&v2(), CPU_STAT, NET_DEV);
    assert_eq!(counters(&tree.proc, &tree.cgroup, ID, 7), None);
}

#[test]
fn a_cgroup_that_changes_while_reading_gives_unknown() {
    let tree = tree(&v2(), CPU_STAT, NET_DEV);
    let other = format!("0::/system.slice/docker-{}.scope\n", "cd".repeat(32));
    let path = tree.proc.join("42/cgroup");
    let read = counters_with(&tree.proc, &tree.cgroup, ID, 42, || {
        std::fs::write(&path, &other).unwrap();
    });
    assert_eq!(read, None);
}

#[test]
fn host_and_shared_networks_cannot_be_measured() {
    assert!(measurable("bridge"));
    assert!(measurable("my-net"));
    assert!(!measurable("host"));
    assert!(!measurable("container:abc"));
}

#[test]
fn the_first_sample_is_never_idle() {
    let mut samples = Samples::default();
    samples.update(ID, started(), at(100, 0, 0));
    assert!(!samples.idle(ID, started(), 1));
}

#[test]
fn quiet_over_idle_hours_of_awake_time_is_idle() {
    let mut samples = Samples::default();
    samples.update(ID, started(), at(100, 0, 0));
    // 0.4 % of a core and 60 KiB an hour, for 24 hours.
    let day = 24 * HOUR;
    samples.update(ID, started(), at(100 + day, day * 4_000, 24 * 60 * 1024));
    assert!(samples.idle(ID, started(), 24));
    assert!(!samples.idle(ID, started(), 25));
    // Another start time is another container.
    assert!(!samples.idle(ID, time("2026-12-02T00:00:00Z"), 24));
    assert!(!samples.idle(ID, started(), 0));
}

#[test]
fn suspend_does_not_count_as_idle() {
    let mut samples = Samples::default();
    samples.update(ID, started(), at(100, 0, 0));
    // A night of suspend: the wall clock moved, the awake time barely did.
    let mut later = at(160, 0, 0);
    later.wall = time("2026-12-23T08:00:00Z");
    samples.update(ID, started(), later);
    assert!(!samples.idle(ID, started(), 1));
}

#[test]
fn a_busy_sample_restarts_the_quiet_time() {
    for busy in [
        // 0.6 % of a core over an hour.
        at(100 + HOUR, HOUR * 6_000, 0),
        // 70 KiB in an hour.
        at(100 + HOUR, 0, 70 * 1024),
    ] {
        let mut samples = Samples::default();
        samples.update(ID, started(), at(100, 0, 0));
        samples.update(ID, started(), busy);
        let quiet = at(
            100 + 3 * HOUR,
            busy.counters.cpu_usec,
            busy.counters.net_bytes,
        );
        samples.update(ID, started(), quiet);
        assert!(samples.idle(ID, started(), 2), "{busy:?}");
        assert!(!samples.idle(ID, started(), 3), "{busy:?}");
    }
}

#[test]
fn going_backwards_or_restarting_resets() {
    for (later, started_at) in [
        // A counter went backwards.
        (at(100 + 3 * HOUR, 5, 10), started()),
        // A reboot: the awake time is lower.
        (at(50, 20, 20), started()),
        // A restart: a new start time.
        (at(100 + 3 * HOUR, 10, 10), time("2026-12-21T00:00:00Z")),
    ] {
        let mut samples = Samples::default();
        samples.update(ID, started(), at(100, 10, 10));
        samples.update(ID, started(), at(100 + 2 * HOUR, 10, 10));
        assert!(samples.idle(ID, started(), 2));
        samples.update(ID, started_at, later);
        assert!(!samples.idle(ID, started_at, 1), "{later:?}");
        assert_eq!(samples.entries.len(), 1);
    }
}

fn full(n: usize) -> String {
    format!("{n:064x}")
}

#[test]
fn only_running_containers_are_kept_up_to_the_cap() {
    let mut samples = Samples::default();
    for n in 0..MAX_ENTRIES + 10 {
        samples.update(&full(n), started(), at(100, 0, 0));
    }
    let keep = [full(1), full(3), full(MAX_ENTRIES + 5)];
    let running: HashSet<&str> = keep.iter().map(String::as_str).collect();
    samples.retain(&running);
    let ids: HashSet<&str> = samples.entries.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, running);
    let all: Vec<String> = (0..MAX_ENTRIES + 10).map(full).collect();
    let mut samples = Samples::default();
    for id in &all {
        samples.update(id, started(), at(100, 0, 0));
    }
    samples.retain(&all.iter().map(String::as_str).collect());
    assert_eq!(samples.entries.len(), MAX_ENTRIES);
}

#[test]
fn the_file_round_trips_with_mode_0600() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let path = temp.path().join("state/cleanup-docker-activity.json");
    assert_eq!(load(&path), Samples::default());
    let mut samples = Samples::default();
    samples.update(ID, started(), at(100, 1, 2));
    save(&path, &samples).unwrap();
    assert_eq!(load(&path), samples);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("{\"version\":1,"), "{text}");
}

#[test]
fn a_bad_or_large_file_starts_fresh() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let path = temp.path().join("activity.json");
    let mut samples = Samples::default();
    samples.update(ID, started(), at(100, 1, 2));
    save(&path, &samples).unwrap();
    let good = std::fs::read_to_string(&path).unwrap();
    for bad in [
        "{not json".to_owned(),
        good.replace("\"version\":1", "\"version\":2"),
        good.replace(ID, "abab"),
        format!("{good}{}", " ".repeat(MAX_FILE as usize)),
    ] {
        std::fs::write(&path, bad).unwrap();
        assert_eq!(load(&path), Samples::default());
    }
}

#[cfg(unix)]
#[test]
fn a_save_that_fails_returns_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let locked = temp.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();
    let root = std::fs::write(locked.join("probe"), "").is_ok();
    let result = save(&locked.join("activity.json"), &Samples::default());
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    if !root {
        assert!(result.is_err());
    }
}

#[test]
fn the_awake_clock_reads_only_on_linux_and_never_goes_back() {
    let first = awake();
    let second = awake();
    assert_eq!(first.is_some(), cfg!(target_os = "linux"));
    assert!(second >= first);
}
