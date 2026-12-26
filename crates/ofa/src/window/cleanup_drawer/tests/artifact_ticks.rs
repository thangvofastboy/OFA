//! What starts ticked, what the phone may remove, and what the AI may pick,
//! for project artifacts that may hold data (a `.venv`, a `dist`), are
//! outside a repository, were found by the walk of the home folder, or sit
//! in a busy project; and for the data of old snap revisions and the
//! administrator's sweeps.
use super::*;
use crate::cleanup::{
    AiCandidate, HomeEntry, HomeScope, ItemKind, PhoneRefusal, SystemEntry, SystemPart, ai_pick,
    fixtures::FileId,
};
use phone::lines;

/// A cache in a Herdr checkout, as one of today's.
fn herdr(kind: cleanup::Kind, path: &str) -> fixtures::Cache {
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

fn home_entry(kind: ItemKind, name: &str, ticked: bool) -> HomeEntry {
    let id = FileId { dev: 1, ino: 2 };
    HomeEntry {
        id,
        kind,
        name: name.into(),
        path: PathBuf::from("/home/u/snap").join(name),
        root: PathBuf::from("/home/u/snap"),
        root_id: id,
        scope: HomeScope::Whole,
        size: CacheSize::Exact(2 << 20),
        ticked,
    }
}

const SAFE: &str = "/w/repo/target";
const VENV: &str = "/w/repo/.venv";
const DIST: &str = "/w/repo/dist";
const OUTSIDE: &str = "/home/u/Downloads/demo/node_modules";
const WALKED: &str = "/home/u/work/shop/node_modules";
const BUSY: &str = "/w/repo/web/node_modules";
const SNAP_DATA: &str = "snap data (code/285)";
const APP_CACHE: &str = "thumbnails";

/// One of each kind of project artifact, home entry and system entry the
/// rules tell apart.
fn listing() -> Listing {
    let mut report = report(Docker::Unavailable(Unavailable::NotInstalled));
    report.caches.found = vec![
        herdr(cleanup::Kind::Cargo, SAFE),
        herdr(cleanup::Kind::Venv, VENV),
        herdr(cleanup::Kind::Dist, DIST),
        fixtures::Cache {
            outside_repo: true,
            root: PathBuf::from("/home/u/Downloads/demo"),
            walked: true,
            ..herdr(cleanup::Kind::Node, OUTSIDE)
        },
        fixtures::Cache {
            walked: true,
            ..herdr(cleanup::Kind::Node, WALKED)
        },
        fixtures::Cache {
            busy: true,
            ..herdr(cleanup::Kind::Node, BUSY)
        },
    ];
    report.home.found = vec![
        home_entry(ItemKind::SnapUserData, SNAP_DATA, false),
        home_entry(ItemKind::AppCache, APP_CACHE, true),
    ];
    report.system.found = vec![
        SystemEntry::AptCache(CacheSize::Exact(5 << 20)),
        SystemEntry::Sweep {
            files: 3,
            part: SystemPart::RotatedLogs,
            size: Some(CacheSize::Exact(3 << 20)),
        },
    ];
    Listing::new(&report, &[])
}

/// The line's label for a system entry.
const APT: &str = "Apt package cache";
const LOGS: &str = "Rotated system logs";

fn candidate<'a>(candidates: &'a [AiCandidate], listing: &Listing, label: &str) -> &'a AiCandidate {
    let id = item_of(listing, label);
    candidates.iter().find(|c| c.index == id).unwrap()
}

#[test]
fn only_a_herdr_checkouts_safe_cache_starts_ticked() {
    let listing = listing();
    assert!(listing.is_ticked(item_of(&listing, SAFE)));
    for label in [VENV, DIST, OUTSIDE, WALKED, BUSY, SNAP_DATA, LOGS, APT] {
        assert!(!listing.is_ticked(item_of(&listing, label)), "{label}");
    }
}

#[test]
fn the_phone_never_removes_what_may_hold_data_or_lies_outside_a_repository() {
    let listing = listing();
    let (offered, _) = lines::offered(&listing);
    let phone = |label: &str| {
        offered
            .iter()
            .find(|line| line.name == label)
            .map(|line| line.phone)
    };
    // A walked or busy cache is still the kind a repository ignores: the
    // phone sees it unticked and may pick it.
    for label in [SAFE, WALKED, BUSY, APP_CACHE] {
        assert_eq!(phone(label), Some(true), "{label}");
    }
    for label in [VENV, DIST, OUTSIDE, SNAP_DATA, LOGS] {
        assert_eq!(phone(label), Some(false), "{label}");
    }
    for label in [VENV, OUTSIDE, SNAP_DATA, LOGS] {
        assert!(
            matches!(
                lines::picked(
                    &listing,
                    &[item_of(&listing, SAFE), item_of(&listing, label)]
                ),
                Err(PhoneRefusal::ComputerOnly(_))
            ),
            "{label}"
        );
    }
    assert!(lines::picked(&listing, &[item_of(&listing, WALKED)]).is_ok());
}

#[test]
fn the_ai_never_picks_a_walked_risky_or_busy_artifact_or_a_sweep() {
    let listing = listing();
    let candidates = listing.ai_candidates(None, cleanup::auto::Allowance::Drawer);
    for label in [SAFE, APP_CACHE, APT] {
        assert!(candidate(&candidates, &listing, label).safe_auto, "{label}");
    }
    let unsafe_ids: Vec<usize> = [VENV, DIST, OUTSIDE, WALKED, BUSY, SNAP_DATA, LOGS]
        .iter()
        .map(|label| {
            assert!(
                !candidate(&candidates, &listing, label).safe_auto,
                "{label}"
            );
            item_of(&listing, label)
        })
        .collect();
    let rules = ai_pick::rule_pick(&candidates, false);
    assert!(rules.indices.contains(&item_of(&listing, SAFE)));
    // Claude asked for everything gets only what is safe.
    let every: Vec<usize> = candidates.iter().map(|c| c.index).collect();
    let answer = format!("{{\"pick\":{every:?},\"summary\":\"all\"}}");
    let claude = ai_pick::pick_with(&candidates, false, "model", |_, _, _| Ok(answer));
    assert!(claude.indices.contains(&item_of(&listing, SAFE)));
    for id in unsafe_ids {
        assert!(!rules.indices.contains(&id), "rules picked {id}");
        assert!(!claude.indices.contains(&id), "Claude picked {id}");
    }
}

#[test]
fn todays_herdr_caches_stay_safe_and_phone_ok() {
    use cleanup::Kind;
    for kind in [
        Kind::Cargo,
        Kind::Gradle,
        Kind::GradleBuild,
        Kind::Node,
        Kind::Python,
    ] {
        let cache = herdr(kind, SAFE);
        assert!(cache.phone_ok() && cache.safe(), "{kind:?}");
    }
    for kind in [Kind::Coverage, Kind::Dist, Kind::Tox, Kind::Venv] {
        let cache = herdr(kind, VENV);
        assert!(!cache.phone_ok() && !cache.safe(), "{kind:?}");
    }
    let outside = fixtures::Cache {
        outside_repo: true,
        ..herdr(Kind::Node, OUTSIDE)
    };
    assert!(!outside.phone_ok() && !outside.safe());
    for cache in [
        fixtures::Cache {
            walked: true,
            ..herdr(Kind::Node, WALKED)
        },
        fixtures::Cache {
            busy: true,
            ..herdr(Kind::Node, BUSY)
        },
    ] {
        assert!(cache.phone_ok() && !cache.safe(), "{cache:?}");
    }
}

#[test]
fn ticking_the_build_caches_group_leaves_what_may_hold_work() {
    let mut listing = listing();
    listing.clear_ticks();
    listing.toggle_group(rows::Kind::Caches);
    assert!(listing.is_ticked(item_of(&listing, SAFE)), "{SAFE}");
    for label in [VENV, DIST, OUTSIDE, WALKED, BUSY] {
        assert!(!listing.is_ticked(item_of(&listing, label)), "{label}");
    }
}
