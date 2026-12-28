//! Running containers no open project uses. A unit is judged by its
//! project root: the outermost Git work tree under `$HOME` that holds its
//! compose folder, or the folder itself. It is junk only when no pane of a
//! connected window is inside that root, no OFA task works in it, and it
//! has been up long enough; anything unknown keeps it. Stopping goes
//! through `cleanup`'s `stop_checked`, which lists and inspects the unit
//! again and calls [`still_junk`] on what it finds.
use crate::cleanup::{
    DockerContainer, DockerUnit, docker_excluded, docker_wanted_up, normalise_path,
};
use chrono::{DateTime, Utc};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// A younger unit may be one a pane is starting now.
pub(crate) const MIN_UNIT_UPTIME: Duration = Duration::from_secs(30 * 60);
/// The most units stopped in one run, oldest first.
pub(crate) const MAX_UNITS: usize = 10;
/// The most folders walked up looking for a work tree's top.
const MAX_DEPTH: usize = 64;

/// What one look judges units against.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Facts<'a> {
    /// Every Herdr daemon of this user is connected and its panes seen.
    /// Without that a detached window's panes are invisible, and Docker is
    /// skipped for the whole run.
    pub(crate) daemons_seen: bool,
    /// `$HOME`, absolute and resolved.
    pub(crate) home: &'a Path,
    /// Names the user keeps, as the drawer's keep list.
    pub(crate) keep: &'a [String],
    pub(crate) now: DateTime<Utc>,
    /// The folders of the panes of every connected local window, of both
    /// looks, with links resolved as `Disk::resolve` does: a pane in either
    /// keeps a project.
    pub(crate) panes: &'a [PathBuf],
    /// Worktrees of OFA tasks still running.
    pub(crate) tasks: &'a [PathBuf],
}

/// The file system questions a root needs, given so tests need no disk.
pub(crate) struct Disk<G, R> {
    /// Whether a folder has a `.git` entry; an entry that cannot be read
    /// counts, which only widens the root.
    pub(crate) has_git: G,
    /// A folder with its links resolved, or as given when it cannot be.
    pub(crate) resolve: R,
}

/// A unit found junk, with the project root it was judged by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct JunkUnit {
    pub(crate) root: PathBuf,
    pub(crate) unit: DockerUnit,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Found {
    /// Oldest first, at most `MAX_UNITS`.
    pub(crate) units: Vec<JunkUnit>,
    /// Junk units past the cap, left running.
    pub(crate) capped: usize,
}

/// Why Docker was left alone for a whole run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Skipped {
    UnconnectedDaemon,
}

/// The junk among `units`.
pub(crate) fn find<G, R>(
    units: &[DockerUnit],
    facts: &Facts<'_>,
    disk: &Disk<G, R>,
) -> Result<Found, Skipped>
where
    G: Fn(&Path) -> bool,
    R: Fn(&Path) -> PathBuf,
{
    if !facts.daemons_seen {
        return Err(Skipped::UnconnectedDaemon);
    }
    let mut junk: Vec<JunkUnit> = units
        .iter()
        .filter_map(|unit| {
            Some(JunkUnit {
                root: root_if_junk(unit, facts, disk)?,
                unit: unit.clone(),
            })
        })
        .collect();
    junk.sort_by_key(|found| youngest(&found.unit));
    let capped = junk.len().saturating_sub(MAX_UNITS);
    junk.truncate(MAX_UNITS);
    Ok(Found {
        units: junk,
        capped,
    })
}

/// Whether `fresh`, the unit as Docker shows it right before the stop, is
/// still junk by `facts` read again, judged by the same root.
pub(crate) fn still_junk<G, R>(
    fresh: &DockerUnit,
    root: &Path,
    facts: &Facts<'_>,
    disk: &Disk<G, R>,
) -> bool
where
    G: Fn(&Path) -> bool,
    R: Fn(&Path) -> PathBuf,
{
    facts.daemons_seen && root_if_junk(fresh, facts, disk).as_deref() == Some(root)
}

/// The unit's project root when every rule says junk; `None` keeps it.
fn root_if_junk<G, R>(unit: &DockerUnit, facts: &Facts<'_>, disk: &Disk<G, R>) -> Option<PathBuf>
where
    G: Fn(&Path) -> bool,
    R: Fn(&Path) -> PathBuf,
{
    let containers = &unit.containers;
    if containers.is_empty()
        || containers
            .iter()
            .any(|container| docker_excluded(container, facts.keep) || docker_wanted_up(container))
    {
        return None;
    }
    let up = (facts.now - youngest(unit)).to_std().ok()?;
    if up < MIN_UNIT_UPTIME {
        return None;
    }
    let folder = normalise_path(Path::new(unit.working_dir.as_deref()?))?;
    let root = root_of(&folder, facts.home, disk)?;
    let open = |path: &PathBuf| path.starts_with(&root) || root.starts_with(path);
    if facts.panes.iter().any(|pane| pane.starts_with(&root)) || facts.tasks.iter().any(open) {
        return None;
    }
    Some(root)
}

/// The outermost work tree top under `home` that holds `folder`, or the
/// folder itself; `None` for `home`, `/`, or a root that holds `home`,
/// where a pane anywhere would decide it. Only a folder under `home` is
/// read from the disk: one elsewhere may be on a hung network mount.
fn root_of<G, R>(folder: &Path, home: &Path, disk: &Disk<G, R>) -> Option<PathBuf>
where
    G: Fn(&Path) -> bool,
    R: Fn(&Path) -> PathBuf,
{
    let under_home = folder.starts_with(home) && folder != home;
    let root = if under_home {
        let folder = (disk.resolve)(folder);
        // A link may lead out of `home`: judge where it leads, unwalked.
        if folder.starts_with(home) && folder != home {
            folder
                .ancestors()
                .take_while(|ancestor| *ancestor != home)
                .take(MAX_DEPTH)
                .filter(|ancestor| (disk.has_git)(ancestor))
                .last()
                .map_or_else(|| folder.clone(), Path::to_path_buf)
        } else {
            folder
        }
    } else {
        folder.to_path_buf()
    };
    (!home.starts_with(&root)).then_some(root)
}

fn youngest(unit: &DockerUnit) -> DateTime<Utc> {
    unit.containers
        .iter()
        .map(|container: &DockerContainer| container.started_at)
        .max()
        .unwrap_or(DateTime::<Utc>::MAX_UTC)
}

/// This machine's disk.
pub(crate) fn live_disk() -> Disk<impl Fn(&Path) -> bool, impl Fn(&Path) -> PathBuf> {
    Disk {
        has_git: |folder: &Path| match std::fs::symlink_metadata(folder.join(".git")) {
            Ok(_) => true,
            Err(error) => error.kind() != std::io::ErrorKind::NotFound,
        },
        resolve: |folder: &Path| {
            std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf())
        },
    }
}
