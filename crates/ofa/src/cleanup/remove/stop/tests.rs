#![allow(clippy::unwrap_used)]
use super::*;
use crate::cleanup::docker::running::{Inspected, Labels, RunningPolicy, Why};
use std::path::{Path, PathBuf};

mod checked;
mod refusals;

const HOST: &str = "unix:///var/run/docker.sock";
const STARTED: [&str; 3] = [
    "2026-12-01T00:00:00Z",
    "2026-12-02T00:00:00Z",
    "2026-12-03T00:00:00Z",
];

fn id(n: usize) -> String {
    format!("{:02x}", n + 1).repeat(32)
}

/// A stand-in Docker CLI that logs every call, lists `ls`, inspects with
/// `inspect` or fails with `inspect.err`, and fails to stop an id listed
/// in `fail`.
fn fake_docker(dir: &Path) -> PathBuf {
    let path = dir.join("docker");
    let dir = dir.display();
    let script = format!(
        r#"#!/bin/sh
echo "$*" >> "{dir}/log"
case "$3 $4" in
  "container ls") cat "{dir}/ls" ;;
  "container inspect")
    if [ -f "{dir}/inspect.err" ]; then cat "{dir}/inspect.err" >&2; exit 1; fi
    cat "{dir}/inspect" ;;
  "container stop")
    if grep -qx "$5" "{dir}/fail" 2>/dev/null; then echo "cannot stop" >&2; exit 1; fi ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#
    );
    crate::test_executable::write(&path, script, 0o700).unwrap();
    path
}

struct Fixture {
    docker: PathBuf,
    folder: PathBuf,
    paths: Paths,
    temp: tempfile::TempDir,
    unit: RunningUnit,
}

impl Fixture {
    /// A compose project of three containers whose folder under a fake
    /// `$HOME` is gone, and Docker showing it as the scan saw it.
    fn new() -> Self {
        let temp = crate::test_tempdir::private_tempdir().unwrap();
        let home = temp.path().join("home");
        std::fs::create_dir(&home).unwrap();
        let folder = home.join("stack");
        let dir = folder.to_string_lossy().into_owned();
        let containers = (0..3)
            .map(|n| Inspected {
                auto_remove: false,
                id: id(n),
                labels: Labels {
                    project: Some("shop".into()),
                    working_dir: Some(dir.clone()),
                    ..Labels::default()
                },
                name: format!("shop-{n}"),
                network_mode: "bridge".into(),
                open_stdin: false,
                pid: 42,
                restart_policy: "no".into(),
                started_at: STARTED[n].parse().unwrap(),
            })
            .collect();
        let unit = RunningUnit {
            folder: Some(folder.clone()),
            policy: RunningPolicy::default(),
            samples: Vec::new(),
            unit: Unit {
                containers,
                project: Some("shop".into()),
                working_dir: Some(dir),
            },
            uptime: None,
            why: vec![Why::Orphaned {
                in_work_tree: false,
            }],
        };
        let fixture = Self {
            docker: fake_docker(temp.path()),
            folder,
            paths: Paths {
                home: Some(home),
                ..Paths::default()
            },
            temp,
            unit,
        };
        fixture.show(&[0, 1, 2], "");
        fixture
    }

    /// Docker lists and inspects containers `members`, with `keep` as each
    /// one's `ofa.keep` label.
    fn show(&self, members: &[usize], keep: &str) {
        let dir = self.folder.to_string_lossy();
        let mut ls = String::new();
        let mut inspect = String::new();
        for &n in members {
            let id = id(n);
            let started = STARTED.get(n).copied().unwrap_or(STARTED[0]);
            ls.push_str(&format!(
                "{id}\tshop-{n}\t\"shop\"\t\"{dir}\"\t\"{keep}\"\t\"\"\t\"\"\n"
            ));
            inspect.push_str(&format!(
                "{id}\ttrue\t{started}\t42\tfalse\tno\tbridge\tfalse\tfalse\tfalse\n"
            ));
        }
        self.write("ls", &ls);
        self.write("inspect", &inspect);
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.temp.path().join(name), text).unwrap();
    }

    fn check(&self) -> Check<'_> {
        Check {
            awake: None,
            docker: self.docker.as_os_str(),
            now: "2026-12-22T00:00:00Z".parse().unwrap(),
            paths: &self.paths,
        }
    }

    fn stop_with(&self, cancelled: &AtomicBool) -> Result<(), Reason> {
        stop_with(&self.unit, HOST, self.check(), cancelled, &mut |_| {})
    }

    fn stop(&self) -> Result<(), Reason> {
        self.stop_with(&AtomicBool::new(false))
    }

    /// The ids `container stop` was run on, in order.
    fn stopped(&self) -> Vec<String> {
        self.log()
            .iter()
            .filter_map(|line| line.strip_prefix(&format!("--host {HOST} container stop ")))
            .map(str::to_owned)
            .collect()
    }

    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.temp.path().join("log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

fn changed(result: Result<(), Reason>) -> Changed {
    match result {
        Err(Reason::Changed(changed)) => changed,
        other => panic!("not a change: {other:?}"),
    }
}

#[test]
fn stops_each_container_by_id_newest_first_with_nothing_else() {
    let fixture = Fixture::new();
    fixture.stop().unwrap();
    assert_eq!(fixture.stopped(), [id(2), id(1), id(0)]);
    for line in fixture.log() {
        let words: Vec<&str> = line.split(' ').collect();
        assert_eq!(words[..2], ["--host", HOST], "{line}");
        assert!(
            matches!(
                words[2..4],
                ["container", "ls"] | ["container", "inspect"] | ["container", "stop"]
            ),
            "{line}"
        );
        if words[3] == "stop" {
            assert_eq!(words.len(), 5, "a plain stop, no -t: {line}");
        }
    }
}

#[test]
fn a_member_gone_or_added_refuses_the_whole_unit() {
    let fixture = Fixture::new();
    fixture.show(&[0, 2], "");
    assert_eq!(changed(fixture.stop()), Changed::NoLongerRunning);
    fixture.show(&[0, 1, 2, 3], "");
    assert_eq!(changed(fixture.stop()), Changed::NoLongerUnused);
    assert!(fixture.stopped().is_empty());
}

#[test]
fn a_restart_since_the_scan_refuses_it() {
    let fixture = Fixture::new();
    fixture.show(&[0, 1, 2], "");
    let inspect = std::fs::read_to_string(fixture.temp.path().join("inspect")).unwrap();
    fixture.write(
        "inspect",
        &inspect.replace(STARTED[1], "2026-12-21T00:00:00Z"),
    );
    assert_eq!(changed(fixture.stop()), Changed::NoLongerRunning);
    assert!(fixture.stopped().is_empty());
}

#[test]
fn a_keep_label_or_the_folder_back_refuses_it() {
    let fixture = Fixture::new();
    fixture.show(&[0, 1, 2], "true");
    assert_eq!(changed(fixture.stop()), Changed::NoLongerUnused);
    fixture.show(&[0, 1, 2], "");
    std::fs::create_dir(&fixture.folder).unwrap();
    assert_eq!(changed(fixture.stop()), Changed::NoLongerUnused);
    assert!(fixture.stopped().is_empty());
}

#[test]
fn only_no_such_container_means_gone_and_any_other_inspect_failure_refuses() {
    let fixture = Fixture::new();
    fixture.write(
        "inspect.err",
        "Error response from daemon: No such container: x\n",
    );
    assert_eq!(changed(fixture.stop()), Changed::NoLongerRunning);
    fixture.write("inspect.err", "permission denied\n");
    assert!(matches!(
        fixture.stop(),
        Err(Reason::Failed(RemoveError::Check(_)))
    ));
    assert!(fixture.stopped().is_empty());
}

#[test]
fn idle_without_counters_now_is_refused() {
    let mut fixture = Fixture::new();
    fixture.unit.why = vec![Why::Idle];
    assert_eq!(changed(fixture.stop()), Changed::NoLongerUnused);
    assert!(fixture.stopped().is_empty());
}

#[test]
fn a_failed_stop_ends_the_unit_and_says_how_many_stopped() {
    let fixture = Fixture::new();
    fixture.write("fail", &format!("{}\n", id(1)));
    let Err(Reason::Failed(RemoveError::Stop(Error::Partial {
        stopped,
        total,
        source,
    }))) = fixture.stop()
    else {
        panic!("not a partial stop");
    };
    assert_eq!((stopped, total), (1, 3));
    assert!(source.is_some());
    // The newest went, the failure stopped the run, the oldest stayed.
    assert_eq!(fixture.stopped(), [id(2), id(1)]);
    assert_eq!(
        Error::Partial {
            stopped: 1,
            total: 3,
            source: None,
        }
        .to_string(),
        "Stopped 1 of 3 containers"
    );
}

#[test]
fn a_cancel_stops_before_the_next_container() {
    let fixture = Fixture::new();
    assert!(matches!(
        fixture.stop_with(&AtomicBool::new(true)),
        Err(Reason::Cancelled)
    ));
    assert!(fixture.stopped().is_empty());

    let cancelled = AtomicBool::new(false);
    let result = stop_with(
        &fixture.unit,
        HOST,
        fixture.check(),
        &cancelled,
        &mut |line| {
            // Once the first stop returned.
            if line.is_none() {
                cancelled.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(
        result,
        Err(Reason::Failed(RemoveError::Stop(Error::Partial {
            stopped: 1,
            total: 3,
            source: None,
        })))
    ));
    assert_eq!(fixture.stopped(), [id(2)]);
}
