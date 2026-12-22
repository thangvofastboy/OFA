//! What the report sends for running containers offered to stop.
use super::*;
use crate::cleanup::{
    DockerLine, FreedGroup, ItemKind, ItemRef, MAX_LINES, Overview, RunningWhy,
    docker::running::{Inspected, Labels, RunningPolicy, RunningUnit, Unit, Why},
    fixtures::Image,
};
use serde_json::json;
use std::time::Duration;

fn unit(project: Option<&str>, names: &[&str], why: Vec<Why>) -> RunningUnit {
    let containers: Vec<Inspected> = names
        .iter()
        .enumerate()
        .map(|(n, name)| Inspected {
            auto_remove: false,
            id: format!("{:02x}", n + 1).repeat(32),
            labels: Labels {
                project: project.map(str::to_owned),
                ..Labels::default()
            },
            name: (*name).into(),
            network_mode: "bridge".into(),
            open_stdin: false,
            pid: 42,
            restart_policy: "no".into(),
            started_at: "2026-12-01T00:00:00Z".parse().unwrap(),
        })
        .collect();
    RunningUnit {
        folder: None,
        policy: RunningPolicy::default(),
        samples: Vec::new(),
        unit: Unit {
            containers,
            project: project.map(str::to_owned),
            working_dir: None,
        },
        uptime: Some(Duration::from_secs(90)),
        why,
    }
}

fn report(items: DockerItems) -> Report {
    Report {
        caches: Default::default(),
        docker: Docker::Local {
            host: "unix:///var/run/docker.sock".into(),
            items,
        },
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    }
}

#[test]
fn a_running_line_and_its_reasons_have_stable_names() {
    let line = DockerLine::Running {
        containers: 2,
        name: "shop".into(),
        project: Some("shop".into()),
        uptime_seconds: Some(90),
        why: vec![
            RunningWhy::Orphaned,
            RunningWhy::TaskEnded,
            RunningWhy::Idle,
            RunningWhy::LongRunning,
        ],
    };
    let value = serde_json::to_value(&line).unwrap();
    assert_eq!(
        value,
        json!({
            "kind": "running",
            "containers": 2,
            "name": "shop",
            "project": "shop",
            "uptime_seconds": 90,
            "why": ["orphaned", "task_ended", "idle", "long_running"],
        })
    );
    let back: DockerLine = serde_json::from_value(value).unwrap();
    assert_eq!(back, line);
    assert_eq!(
        serde_json::to_value(ItemKind::RunningContainer).unwrap(),
        "running_container"
    );
    assert_eq!(
        FreedGroup::from(ItemKind::RunningContainer),
        FreedGroup::Docker
    );
}

#[test]
fn running_units_come_first_and_the_cap_never_hides_one() {
    let images = (0..MAX_LINES)
        .map(|n| Image {
            id: format!("sha256:{n:064x}"),
            size: Some(1),
        })
        .collect();
    let found = report(DockerItems {
        images,
        offered: vec![
            unit(
                Some("shop"),
                &["web", "db"],
                vec![Why::Orphaned { in_work_tree: true }],
            ),
            unit(None, &["lone"], vec![Why::Idle, Why::LongRunning]),
        ],
        ..DockerItems::default()
    });
    let overview = Overview::new(&found, &[]);
    let lines = &overview.docker.group.lines;
    assert_eq!(overview.docker.group.count, MAX_LINES + 2);
    assert_eq!(
        lines[..2],
        [
            DockerLine::Running {
                containers: 2,
                name: "shop".into(),
                project: Some("shop".into()),
                uptime_seconds: Some(90),
                why: vec![RunningWhy::Orphaned],
            },
            DockerLine::Running {
                containers: 1,
                name: "lone".into(),
                project: None,
                uptime_seconds: Some(90),
                why: vec![RunningWhy::Idle, RunningWhy::LongRunning],
            },
        ]
    );
    // Each unit is one item, named as its line is, that a removal stops.
    let running: Vec<ItemRef> = found
        .items()
        .iter()
        .map(|item| ItemRef::from(item.target()))
        .filter(|item| item.kind == ItemKind::RunningContainer)
        .collect();
    assert_eq!(
        running
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        ["shop", "lone"]
    );
    assert!(!overview.nothing_to_clean);
}
