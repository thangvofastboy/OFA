//! What an automatic run may delete: every kind of item decided, logs only
//! here and never in the drawer's own pick, and a plan that checks the
//! pick again.
use super::*;
use crate::cleanup::{
    docker::{
        Container, Volume,
        running::{RunningPolicy, RunningUnit, Unit},
    },
    fixtures::{Prune, Snap},
    system::Part,
};

const HOST: &str = "unix:///var/run/docker.sock";

/// A running unit with no container, which the rules never look into.
fn running_unit() -> RunningUnit {
    RunningUnit {
        folder: Some(PathBuf::from("/w/svc")),
        policy: RunningPolicy::default(),
        samples: Vec::new(),
        unit: Unit {
            containers: Vec::new(),
            project: Some("svc".into()),
            working_dir: None,
        },
        uptime: None,
        why: Vec::new(),
    }
}

/// Every kind of target, with whether an automatic run may delete it.
fn decided() -> Vec<(&'static str, Target, bool)> {
    let mut all = vec![
        (
            "build cache",
            Target::BuildCache {
                host: HOST.into(),
                size: 1,
            },
            true,
        ),
        ("safe artifact", Target::Cache(cache("a", 1, false)), true),
        ("busy artifact", Target::Cache(cache("b", 1, true)), false),
        (
            "stopped container",
            Target::Container {
                container: Container {
                    age: None,
                    id: "c1".into(),
                    name: "db".into(),
                    project: None,
                },
                host: HOST.into(),
            },
            false,
        ),
        (
            "dangling image",
            Target::Image {
                host: HOST.into(),
                image: image("i1", 1),
            },
            true,
        ),
        (
            "prune",
            Target::Prune(Prune {
                entries: vec!["gone".into()],
                repo: "/w/r".into(),
            }),
            false,
        ),
        (
            "running unit",
            Target::Running {
                host: HOST.into(),
                unit: running_unit(),
            },
            false,
        ),
        (
            "volume",
            Target::Volume {
                host: HOST.into(),
                volume: Volume {
                    name: "pg".into(),
                    size: Some(1),
                },
            },
            false,
        ),
        ("merged worktree", Target::Workspace(worktree()), true),
        (
            "apt cache",
            system(SystemEntry::AptCache(CacheSize::Exact(1))),
            false,
        ),
        ("journal", system(SystemEntry::Journal(1)), false),
        ("package", system(package()), false),
        (
            "snap",
            system(SystemEntry::Snap(Snap {
                name: "core".into(),
                revision: "1".into(),
                size: Some(1),
            })),
            false,
        ),
    ];
    for part in Part::ALL {
        all.push((
            "sweep",
            system(SystemEntry::Sweep {
                files: 1,
                part: *part,
                size: None,
            }),
            false,
        ));
    }
    // Home entries, ticked or not, by kind.
    for (kind, ticked, allowed) in [
        (ItemKind::AppCache, true, true),
        (ItemKind::AppCache, false, false),
        (ItemKind::DevCache, true, true),
        (ItemKind::IdeCache, true, true),
        (ItemKind::Trash, true, false),
        (ItemKind::TempEntry, true, false),
        (ItemKind::SnapUserData, true, false),
        (ItemKind::UserLog, false, true),
        (ItemKind::UserLog, true, true),
    ] {
        all.push(("home entry", Target::Home(home(kind, ticked)), allowed));
    }
    all
}

#[test]
fn every_kind_of_item_is_decided() {
    for (name, target, want) in decided() {
        assert_eq!(allowed(&target, false), want, "{name}: {target:?}");
    }
}

#[test]
fn nothing_open_in_a_pane_is_ever_allowed() {
    for (name, target, _) in decided() {
        assert!(!allowed(&target, true), "{name}: {target:?}");
    }
}

#[test]
fn logs_are_an_allowance_of_automatic_runs_only() {
    let log = Target::Home(home(ItemKind::UserLog, false));
    // The drawer's and the phone's pick are unchanged: never a log.
    assert!(!is_safe_auto(&log, false));
    assert!(!Allowance::Drawer.permits(&log, false));
    assert!(Allowance::Auto.permits(&log, false));
    assert!(!Allowance::Auto.permits(&log, true));
    // The drawer still offers what it offered, administrator's groups too.
    let journal = system(SystemEntry::Journal(1));
    assert!(Allowance::Drawer.permits(&journal, false));
    assert!(!Allowance::Auto.permits(&journal, false));
}

/// A report whose items are, in order: a safe artifact, a volume, an
/// image and a log.
fn mixed() -> Vec<Item> {
    let mut found = report();
    found.caches.found.push(cache("a", 100, false));
    found.docker = Docker::Local {
        host: HOST.into(),
        items: DockerItems {
            images: vec![image("i1", 300)],
            volumes: vec![Volume {
                name: "pg".into(),
                size: Some(200),
            }],
            ..DockerItems::default()
        },
    };
    found.home.found.push(home(ItemKind::UserLog, false));
    found.items()
}

fn kinds(plan: &AutoPlan) -> Vec<&'static str> {
    plan.items
        .iter()
        .map(|item| match item.target() {
            Target::Cache(_) => "cache",
            Target::Image { .. } => "image",
            Target::Home(_) => "log",
            Target::Volume { .. } => "volume",
            _ => "other",
        })
        .collect()
}

/// Candidates for every item of `items`, sized by kind.
fn candidates(items: &[Item]) -> Vec<AiCandidate> {
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let bytes = match item.target() {
                Target::Cache(_) => 100,
                Target::Volume { .. } => 200,
                Target::Image { .. } => 300,
                _ => 1 << 20,
            };
            candidate(index, bytes, false)
        })
        .collect()
}

#[test]
fn the_plan_checks_the_pick_again_and_keeps_scan_order() {
    let items = mixed();
    assert_eq!(items.len(), 4, "{items:?}");
    let candidates = candidates(&items);
    // Claude names everything, an unknown id and a repeat, out of order.
    let all: Vec<usize> = (0..items.len()).rev().chain([999, 0]).collect();
    let plan = plan(&items, &candidates, &pick(&all), NO_CAP);
    let mut want = kinds_of(&items);
    want.retain(|kind| *kind != "volume");
    assert_eq!(kinds(&plan), want);
    assert_eq!(plan.bytes, 100 + 300 + (1 << 20));
    assert!(!plan.over_cap);
}

fn kinds_of(items: &[Item]) -> Vec<&'static str> {
    kinds(&AutoPlan {
        items: items.to_vec(),
        ..AutoPlan::default()
    })
}

#[test]
fn a_line_open_when_the_pick_was_made_is_left_out() {
    let items = mixed();
    let mut candidates = candidates(&items);
    for candidate in &mut candidates {
        candidate.open = true;
    }
    let every: Vec<usize> = (0..items.len()).collect();
    let plan = plan(&items, &candidates, &pick(&every), NO_CAP);
    assert!(plan.items.is_empty());
    assert!(!plan.over_cap);
}

#[test]
fn the_plan_stops_at_the_byte_and_item_caps() {
    let items = mixed();
    let candidates = candidates(&items);
    let every: Vec<usize> = (0..items.len()).collect();
    let bytes = Limits {
        max_bytes: 450,
        max_items: MAX_AUTO_ITEMS,
    };
    let capped = plan(&items, &candidates, &pick(&every), bytes);
    assert_eq!(capped.bytes, 400);
    assert_eq!(capped.items.len(), 2);
    assert_eq!(capped.ids.len(), capped.items.len());
    assert!(capped.over_cap);

    let one = Limits {
        max_bytes: u64::MAX,
        max_items: 1,
    };
    let capped = plan(&items, &candidates, &pick(&every), one);
    assert_eq!(capped.items.len(), 1);
    assert!(capped.over_cap);
}

#[test]
fn a_plan_that_would_run_a_command_as_the_administrator_is_refused() {
    let mut found = report();
    found
        .system
        .found
        .push(SystemEntry::AptCache(CacheSize::Exact(1)));
    let plan = AutoPlan {
        bytes: 1,
        items: found.items(),
        ..AutoPlan::default()
    };
    let snapshot = crate::sidebar::layout_tests::snapshot(1);
    let refused = plan.selection(&snapshot, |_| None::<Box<PullRequest>>);
    assert!(matches!(refused, Err(Error::NeedsRoot)));
}

#[test]
fn a_plan_never_remembers_polkit() {
    let mut found = report();
    found.caches.found.push(cache("a", 1, false));
    let plan = AutoPlan {
        bytes: 1,
        items: found.items(),
        ..AutoPlan::default()
    };
    let snapshot = crate::sidebar::layout_tests::snapshot(1);
    let Ok(selection) = plan.selection(&snapshot, |_| None::<Box<PullRequest>>) else {
        panic!("a plan without administrator items is refused");
    };
    assert!(!selection.remember_polkit());
    assert_eq!(selection.items().len(), 1);
}
