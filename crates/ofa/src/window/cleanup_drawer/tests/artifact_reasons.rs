//! What each line of a project artifact, a dev tool cache or a sweep says
//! beside its name when the name alone could mislead.
use super::*;
use crate::cleanup::{HomeEntry, HomeScope, ItemKind, SystemEntry, SystemPart, fixtures::FileId};

fn cache(kind: cleanup::Kind, path: &str) -> fixtures::Cache {
    fixtures::Cache {
        busy: false,
        kind,
        outside_repo: false,
        path: PathBuf::from(path),
        root: PathBuf::from("/w/repo"),
        size: CacheSize::Exact(1 << 20),
        walked: false,
    }
}

fn dev_cache(name: &str) -> HomeEntry {
    let id = FileId { dev: 1, ino: 2 };
    HomeEntry {
        id,
        kind: ItemKind::DevCache,
        name: name.into(),
        path: PathBuf::from("/home/u/.cache").join(name),
        root: PathBuf::from("/home/u/.cache"),
        root_id: id,
        scope: HomeScope::Whole,
        size: CacheSize::Exact(2 << 20),
        ticked: false,
    }
}

fn sweep(part: SystemPart) -> SystemEntry {
    SystemEntry::Sweep {
        files: 1,
        part,
        size: Some(CacheSize::Exact(1 << 20)),
    }
}

fn reason(listing: &Listing, label: &str) -> Option<String> {
    listing
        .groups
        .iter()
        .flat_map(|group| &group.lines)
        .find(|line| line.label == label)
        .unwrap_or_else(|| panic!("no line {label}"))
        .reason
        .clone()
}

#[test]
fn each_artifact_line_says_why_it_is_not_just_a_build_cache() {
    let mut found = report(Docker::Unavailable(Unavailable::NotInstalled));
    found.caches.found = vec![
        cache(cleanup::Kind::Cargo, "/w/repo/target"),
        cache(cleanup::Kind::Venv, "/w/repo/.venv"),
        cache(cleanup::Kind::Dist, "/w/repo/dist"),
        fixtures::Cache {
            outside_repo: true,
            walked: true,
            ..cache(cleanup::Kind::Node, "/home/u/Downloads/demo/node_modules")
        },
        fixtures::Cache {
            walked: true,
            ..cache(cleanup::Kind::Node, "/home/u/work/shop/node_modules")
        },
        // Busy says the most, even of a venv found by the walk.
        fixtures::Cache {
            busy: true,
            walked: true,
            ..cache(cleanup::Kind::Venv, "/home/u/work/api/.venv")
        },
    ];
    let listing = Listing::new(&found, &[]);
    let says = |label: &str| reason(&listing, label);
    assert_eq!(says("/w/repo/target"), None);
    assert_eq!(
        says("/w/repo/.venv").as_deref(),
        Some("Python environment: may hold packages you installed by hand")
    );
    assert_eq!(
        says("/w/repo/dist").as_deref(),
        Some("Build output (ignored by Git)")
    );
    assert_eq!(
        says("/home/u/Downloads/demo/node_modules").as_deref(),
        Some("Not in a Git repository")
    );
    assert_eq!(
        says("/home/u/work/shop/node_modules").as_deref(),
        Some("Not in a Herdr workspace")
    );
    assert_eq!(
        says("/home/u/work/api/.venv").as_deref(),
        Some("A program is working in this project")
    );
}

#[test]
fn dev_cache_and_sweep_lines_say_what_their_name_hides() {
    let mut found = report(Docker::Unavailable(Unavailable::NotInstalled));
    found.home.found = vec![
        dev_cache(cleanup::PNPM_STORE),
        dev_cache(cleanup::PLAYWRIGHT_BROWSERS),
        dev_cache("uv"),
    ];
    found.system.found = vec![
        sweep(SystemPart::RotatedLogs),
        sweep(SystemPart::SnapdCache),
        sweep(SystemPart::Coredumps),
    ];
    let listing = Listing::new(&found, &[]);
    let says = |label: &str| reason(&listing, label);
    assert_eq!(
        says("pnpm store").as_deref(),
        Some("Installed packages keep their files")
    );
    assert_eq!(
        says("Playwright browsers").as_deref(),
        Some("Downloaded again when tests need them")
    );
    assert_eq!(says("uv"), None);
    assert_eq!(
        says("Rotated system logs").as_deref(),
        Some("Old compressed and numbered log files; current logs stay")
    );
    assert_eq!(
        says("Snap download cache").as_deref(),
        Some("Only snapd can read it")
    );
    assert_eq!(says("Core dumps"), None);
}
