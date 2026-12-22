//! A running unit is never stopped through another daemon than the one
//! the scan listed it on: the endpoint is pinned before any re-check.
#![cfg(target_os = "linux")]

use super::remove::{HOST, fake_docker, no_system};
use super::*;
use crate::cleanup::{
    docker::{
        Docker, DockerItems, Environment,
        running::{Inspected, Labels, RunningPolicy, RunningUnit, Unit, Why},
    },
    remove::{Changed, Reason, Selection, Tools, remove_with},
};
use crate::pull_request::PullRequest;
use std::sync::atomic::AtomicBool;

fn orphan() -> RunningUnit {
    let labels = Labels {
        project: Some("shop".into()),
        working_dir: Some("/home/u/shop".into()),
        ..Labels::default()
    };
    let container = Inspected {
        auto_remove: false,
        id: "ab".repeat(32),
        labels,
        name: "shop-1".into(),
        network_mode: "bridge".into(),
        open_stdin: false,
        pid: 42,
        restart_policy: "no".into(),
        started_at: "2026-12-01T00:00:00Z".parse().unwrap(),
    };
    RunningUnit {
        folder: None,
        policy: RunningPolicy::default(),
        samples: Vec::new(),
        unit: Unit {
            containers: vec![container],
            project: Some("shop".into()),
            working_dir: Some("/home/u/shop".into()),
        },
        uptime: None,
        why: vec![Why::Orphaned {
            in_work_tree: false,
        }],
    }
}

#[test]
fn another_endpoint_than_the_scanned_one_stops_nothing() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let docker = fake_docker(temp.path());
    let found = Report {
        caches: Default::default(),
        docker: Docker::Local {
            host: HOST.into(),
            items: DockerItems {
                offered: vec![orphan()],
                ..DockerItems::default()
            },
        },
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    };
    let outcome = remove_with(
        Selection::new(
            found.items(),
            &crate::sidebar::layout_tests::snapshot(0),
            |_| None::<&PullRequest>,
        ),
        Tools {
            docker: docker.as_os_str(),
            environment: Environment {
                docker_host: Some("tcp://10.0.0.2:2375"),
                runtime_dir: None,
            },
            system: no_system(),
        },
        &AtomicBool::new(false),
        |_| {},
    );
    assert!(outcome.done.is_empty());
    assert_eq!(outcome.skipped.len(), 1);
    assert!(matches!(
        outcome.skipped[0].reason,
        Reason::Changed(Changed::Endpoint)
    ));
    assert!(!temp.path().join("log").exists());
}
