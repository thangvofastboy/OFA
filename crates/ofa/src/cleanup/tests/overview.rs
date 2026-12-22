use super::*;
use crate::cleanup::overview::MAX_LINES;
use crate::merged_cleanup::Skip;
use fixtures::{Cache, Container, Image, Prune, Unmanaged, Volume, Worktree};
use serde_json::json;
use std::time::Duration;

fn report(docker: Docker) -> Report {
    Report {
        caches: Default::default(),
        docker,
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    }
}

fn local(items: DockerItems) -> Docker {
    Docker::Local {
        host: "unix:///var/run/docker.sock".into(),
        items,
    }
}

fn tree(label: &str, state: WorktreeState) -> Worktree {
    Worktree {
        focused: false,
        label: label.into(),
        number: Some(7),
        path: Some(PathBuf::from(format!("/w/{label}"))),
        size: Some(CacheSize::Exact(2048)),
        state,
        workspace: label.into(),
    }
}

fn cache(root: &str, size: CacheSize) -> Cache {
    Cache {
        busy: false,
        kind: Kind::GradleBuild,
        outside_repo: false,
        path: Path::new(root).join("build"),
        root: PathBuf::from(root),
        size,
        walked: false,
    }
}

fn overview(report: &Report) -> serde_json::Value {
    serde_json::to_value(Overview::new(report, &[PathBuf::from("/w/app/src")])).unwrap()
}

#[test]
fn worktrees_have_stable_keys_for_what_is_kept_and_what_is_unknown() {
    let mut found = report(Docker::Unavailable(Unavailable::NotInstalled));
    found.worktrees.workspaces = vec![
        tree("dirty", WorktreeState::Kept(Kept::Skip(Skip::Dirty))),
        tree("unknown", WorktreeState::NoPrData),
        tree("app", WorktreeState::Removable),
        tree("busy", WorktreeState::Kept(Kept::Skip(Skip::AgentBusy))),
        tree("broken", WorktreeState::Kept(Kept::CheckFailed)),
    ];
    found.worktrees.unmanaged = vec![Unmanaged {
        branch: Some("old".into()),
        detached: false,
        locked: true,
        path: "/w/old".into(),
        prunable: None,
        repo: "/w/.git".into(),
        size: None,
    }];
    found.worktrees.prune = vec![Prune {
        entries: vec!["worktrees/x: gone".into(), "worktrees/y: gone".into()],
        repo: "/w/.git".into(),
    }];
    let line = |name: &str, number: u64, verdict: &str, kept: serde_json::Value, open: bool| {
        json!({
            "kind": "workspace", "focused": false, "kept": kept, "name": name,
            "number": number, "open": open, "path": format!("/w/{name}"),
            "size": {"bytes": 2048, "exact": true}, "verdict": verdict,
        })
    };
    let worktrees = overview(&found)["worktrees"].clone();
    // What can be removed leads, so a cap never hides it.
    assert_eq!(
        worktrees["lines"],
        json!([
            line("app", 7, "removable", json!(null), true),
            line("dirty", 7, "kept", json!("dirty"), false),
            line("unknown", 7, "no_pr_data", json!(null), false),
            line("busy", 7, "kept", json!("agent_busy"), false),
            line("broken", 7, "kept", json!("check_failed"), false),
            {"kind": "unmanaged", "branch": "old", "locked": true, "open": false,
             "path": "/w/old", "prunable": false, "size": null},
            {"kind": "prune", "entries": 2, "repo": "/w/.git"},
        ])
    );
    assert_eq!(worktrees["count"], 7);
    assert_eq!(worktrees["truncated"], false);
    // Only the removable one is counted, and a worktree whose pull request
    // is unknown makes the total a lower bound.
    assert_eq!(worktrees["total"], json!({"at_least": true, "bytes": 2048}));
    assert_eq!(worktrees["incomplete"], false);
}

#[test]
fn every_kept_reason_has_its_own_key() {
    let keys: Vec<serde_json::Value> = [
        Kept::CheckFailed,
        Kept::Skip(Skip::AgentBusy),
        Kept::Skip(Skip::ArchiveScript),
        Kept::Skip(Skip::Dirty),
        Kept::Skip(Skip::HeadMoved),
        Kept::Skip(Skip::IgnoredFiles),
    ]
    .into_iter()
    .map(|kept| serde_json::to_value(KeptBecause::from(kept)).unwrap())
    .collect();
    assert_eq!(
        keys,
        [
            "check_failed",
            "agent_busy",
            "archive_script",
            "dirty",
            "head_moved",
            "ignored_files"
        ]
    );
}

#[test]
fn caches_say_where_and_whether_the_size_is_a_lower_bound() {
    let mut found = report(Docker::Unavailable(Unavailable::NotInstalled));
    found.caches.found = vec![
        cache("/w/app", CacheSize::Exact(100)),
        cache("/w/lib", CacheSize::AtLeast(50)),
    ];
    found.caches.incomplete = vec![PathBuf::from("/w/big")];
    let caches = overview(&found)["caches"].clone();
    assert_eq!(
        caches["lines"],
        json!([
            {"kind": "gradle_build", "open": true, "path": "/w/app/build",
             "size": {"bytes": 100, "exact": true}},
            {"kind": "gradle_build", "open": false, "path": "/w/lib/build",
             "size": {"bytes": 50, "exact": false}},
        ])
    );
    assert_eq!(caches["total"], json!({"at_least": true, "bytes": 150}));
    assert_eq!(caches["incomplete"], true);
}

#[test]
fn docker_says_whether_it_is_local_remote_or_unavailable() {
    let local = overview(&report(local(DockerItems {
        build_cache: Some(10),
        containers: vec![Container {
            age: Some(Duration::from_secs(90)),
            id: "c1".into(),
            name: "db".into(),
            project: Some("shop".into()),
        }],
        images: vec![Image {
            id: "sha256:aaa".into(),
            size: Some(5),
        }],
        volumes: vec![Volume {
            name: "pgdata".into(),
            size: None,
        }],
        ..DockerItems::default()
    })))["docker"]
        .clone();
    assert_eq!(local["availability"], "local");
    assert_eq!(local["host"], "unix:///var/run/docker.sock");
    assert_eq!(
        local["lines"],
        json!([
            {"kind": "image", "id": "sha256:aaa", "size": {"bytes": 5, "exact": true}},
            {"kind": "container", "age_seconds": 90, "name": "db", "project": "shop"},
            {"kind": "volume", "name": "pgdata", "size": null},
            {"kind": "build_cache", "size": {"bytes": 10, "exact": true}},
        ])
    );
    // A volume of unknown size makes the total a lower bound.
    assert_eq!(local["total"], json!({"at_least": true, "bytes": 15}));

    let other = |docker| overview(&report(docker))["docker"].clone();
    let remote = other(Docker::Remote {
        host: "ssh://box".into(),
    });
    assert_eq!(
        remote,
        json!({"availability": "remote", "host": "ssh://box", "count": 0,
               "incomplete": false, "lines": [], "total": null, "truncated": false})
    );
    assert_eq!(
        other(Docker::Unavailable(Unavailable::NotInstalled))["availability"],
        "not_installed"
    );
    let down = other(Docker::Unavailable(Unavailable::NotResponding(
        "x".repeat(500),
    )));
    assert_eq!(down["availability"], "not_responding");
    assert_eq!(down["detail"].as_str().unwrap().len(), 200);
}

#[test]
fn a_group_keeps_its_first_lines_and_the_totals_of_all_of_them() {
    let mut found = report(Docker::Unavailable(Unavailable::NotInstalled));
    let many = MAX_LINES + 10;
    found.caches.found = (0..many)
        .map(|n| cache(&format!("/w/{n}"), CacheSize::Exact(10)))
        .collect();
    let caches = overview(&found)["caches"].clone();
    assert_eq!(caches["lines"].as_array().unwrap().len(), MAX_LINES);
    assert_eq!(caches["count"], many);
    assert_eq!(caches["truncated"], true);
    assert_eq!(caches["total"]["bytes"], many * 10);
    // Under the cap nothing is cut.
    found.caches.found.truncate(MAX_LINES);
    assert_eq!(overview(&found)["caches"]["truncated"], false);
}

#[test]
fn nothing_to_clean_follows_what_the_scan_offers() {
    let mut found = report(Docker::Unavailable(Unavailable::NotInstalled));
    assert_eq!(overview(&found)["nothing_to_clean"], true);
    // Listed and kept is still nothing to clean.
    found
        .worktrees
        .workspaces
        .push(tree("dirty", WorktreeState::Kept(Kept::Skip(Skip::Dirty))));
    assert_eq!(overview(&found)["nothing_to_clean"], true);
    found
        .caches
        .found
        .push(cache("/w/app", CacheSize::Exact(1)));
    assert_eq!(overview(&found)["nothing_to_clean"], false);
}

#[test]
fn an_item_is_named_by_its_kind_and_the_name_its_group_shows() {
    let mut found = report(local(DockerItems {
        build_cache: Some(10),
        ..DockerItems::default()
    }));
    found.caches.found = vec![cache("/w/app", CacheSize::Exact(1))];
    found.worktrees.workspaces = vec![tree("app", WorktreeState::Removable)];
    let named: Vec<serde_json::Value> = found
        .items()
        .iter()
        .map(|item| serde_json::to_value(ItemRef::from(item.target())).unwrap())
        .collect();
    assert_eq!(
        named,
        [
            json!({"kind": "cache", "name": "/w/app/build"}),
            json!({"kind": "build_cache", "name": ""}),
            json!({"kind": "workspace", "name": "app"}),
        ]
    );
}

#[test]
fn long_text_is_clipped() {
    let mut found = report(Docker::Unavailable(Unavailable::NotInstalled));
    found.worktrees.workspaces = vec![tree(&"n".repeat(1000), WorktreeState::Removable)];
    let line = overview(&found)["worktrees"]["lines"][0].clone();
    assert_eq!(line["name"].as_str().unwrap().chars().count(), 200);
    assert_eq!(line["path"].as_str().unwrap().chars().count(), 200);
}
