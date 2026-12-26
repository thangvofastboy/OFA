//! Shared fixtures for the automatic clean up's rules.
use super::*;
use crate::cleanup::{
    CacheSize, Docker, DockerItems, HomeEntry, HomeScope, Kind, Report, SystemEntry, WorktreeState,
    fixtures::{Cache, FileId, Image, Package, Worktree},
};
use std::path::PathBuf;

mod filter;

fn report() -> Report {
    Report {
        caches: Default::default(),
        docker: Docker::Local {
            host: "unix:///var/run/docker.sock".into(),
            items: DockerItems::default(),
        },
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    }
}

/// A Cargo `target/` in `/w/<name>`, safe unless `busy`.
fn cache(name: &str, bytes: u64, busy: bool) -> Cache {
    let root = PathBuf::from("/w").join(name);
    Cache {
        busy,
        kind: Kind::Cargo,
        outside_repo: false,
        path: root.join("target"),
        root,
        size: CacheSize::Exact(bytes),
        walked: false,
    }
}

fn home(kind: ItemKind, ticked: bool) -> HomeEntry {
    let id = FileId { dev: 1, ino: 2 };
    HomeEntry {
        id,
        kind,
        name: format!("{kind:?}"),
        path: PathBuf::from("/home/u/.cache/entry"),
        root: PathBuf::from("/home/u/.cache"),
        root_id: id,
        scope: HomeScope::Whole,
        size: CacheSize::Exact(1 << 20),
        ticked,
    }
}

fn image(id: &str, bytes: u64) -> Image {
    Image {
        id: id.into(),
        size: Some(bytes),
    }
}

fn worktree() -> Worktree {
    Worktree {
        focused: false,
        label: "done".into(),
        number: Some(8),
        path: Some(PathBuf::from("/w/done")),
        size: Some(CacheSize::Exact(1 << 20)),
        state: WorktreeState::Removable,
        workspace: "w4".into(),
    }
}

fn system(entry: SystemEntry) -> Target {
    Target::System(entry)
}

fn package() -> SystemEntry {
    SystemEntry::Package(Package {
        kernel: false,
        name: "old-lib".into(),
    })
}

/// A candidate line for item `index`, as the drawer's listing builds it.
fn candidate(index: usize, bytes: u64, open: bool) -> AiCandidate {
    AiCandidate {
        index,
        group: "caches",
        label: format!("item {index}"),
        bytes,
        // As a forged or careless pick would claim.
        safe_auto: true,
        default_ticked: false,
        phone_eligible: false,
        system: false,
        open,
        reason: None,
    }
}

fn pick(indices: &[usize]) -> AiPickResult {
    AiPickResult {
        indices: indices.to_vec(),
        source: crate::cleanup::AiPickSource::Claude,
        summary: String::new(),
    }
}

const NO_CAP: Limits = Limits {
    max_bytes: u64::MAX,
    max_items: MAX_AUTO_ITEMS,
};
