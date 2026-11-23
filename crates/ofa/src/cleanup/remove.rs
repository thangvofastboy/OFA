//! Removing what a scan offered, one item at a time after the user confirms.
//! Only items minted from a [`Report`] are accepted, and each is checked
//! again just before it goes: whatever changed since the scan is skipped
//! with its reason, never removed anyway. Nothing here forces: the one
//! option of that kind is `builder prune -f`, which only skips its prompt.
//!
//! Workspace worktrees are not removed here. [`remove`] probes them last,
//! and the window then asks the daemon through `merged_cleanup`'s own
//! `worktree.remove`, after [`verdict`] decides them again against the live
//! snapshot.

use super::{
    Error as ScanError, MAX_OUTPUT, Report,
    caches::{Cache, CacheSize},
    docker::{self, Container, Docker, Endpoint, Environment, Image, Volume},
    git_args,
    worktrees::{Prune, Worktree, WorktreeState, prune_preview},
};
use crate::{
    merged_cleanup::{self, Action, Candidate, Skip},
    pull_request::{Input, PullRequest},
};
use herdr_client::protocol::ClientShellSnapshot;
use std::{
    collections::HashSet,
    ffi::OsStr,
    ops::Deref,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// How long one removal command may take; pruning the builder cache can
/// take minutes.
const REMOVE_TIMEOUT: Duration = Duration::from_secs(600);
/// How long resolving a workspace's checkout again may take.
const CHECKOUT_DEADLINE: Duration = Duration::from_secs(15);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("could not check again before removing")]
    Check(#[source] Box<ScanError>),
    #[error("the removal failed")]
    Command(#[source] Box<ScanError>),
    #[error("could not delete {}", path.display())]
    Delete {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("could not check the worktree again")]
    Probe(#[source] Box<crate::Error>),
    #[error("could not ask the daemon to remove the worktree")]
    Queue(#[source] Box<crate::Error>),
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    // keep-sorted end
}

/// What an item is. Anyone may read it; only a [`Report`] makes an [`Item`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    // keep-sorted start
    BuildCache { host: String, size: u64 },
    Cache(Cache),
    Container { container: Container, host: String },
    Image { host: String, image: Image },
    Prune(Prune),
    Volume { host: String, volume: Volume },
    Workspace(Worktree),
    // keep-sorted end
}

/// One thing the scan offered for removal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Item(Target);

impl Item {
    pub(crate) fn target(&self) -> &Target {
        &self.0
    }
}

impl Report {
    /// Everything this report offers for removal: caches, this machine's
    /// Docker leftovers on the host that was scanned, prunable worktree
    /// metadata, and removable workspace worktrees. Kept or unknown
    /// worktrees and unmanaged checkouts are never offered.
    pub(crate) fn items(&self) -> Vec<Item> {
        let mut items: Vec<Item> = self
            .caches
            .found
            .iter()
            .cloned()
            .map(|cache| Item(Target::Cache(cache)))
            .collect();
        if let Docker::Local { host, items: found } = &self.docker {
            let host = || host.clone();
            items.extend(found.images.iter().map(|image| {
                Item(Target::Image {
                    host: host(),
                    image: image.clone(),
                })
            }));
            items.extend(found.containers.iter().map(|container| {
                Item(Target::Container {
                    container: container.clone(),
                    host: host(),
                })
            }));
            items.extend(
                found
                    .build_cache
                    .filter(|size| *size > 0)
                    .map(|size| Item(Target::BuildCache { host: host(), size })),
            );
            items.extend(found.volumes.iter().map(|volume| {
                Item(Target::Volume {
                    host: host(),
                    volume: volume.clone(),
                })
            }));
        }
        items.extend(
            self.worktrees
                .prune
                .iter()
                .filter(|prune| !prune.entries.is_empty())
                .map(|prune| Item(Target::Prune(prune.clone()))),
        );
        items.extend(
            self.worktrees
                .workspaces
                .iter()
                .filter(|tree| tree.state == WorktreeState::Removable)
                .map(|tree| Item(Target::Workspace(tree.clone()))),
        );
        items
    }
}

/// What differs from the scan, so an item was left alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Changed {
    // keep-sorted start
    /// The daemon restarted; its workspace IDs are new.
    Boot,
    /// Docker would now talk to another daemon than the one scanned.
    Endpoint,
    /// Git ignores it no longer, or now tracks a file in it.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    GitKeeps,
    /// It is no longer there.
    Gone,
    /// It is now a symbolic link.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    Link,
    /// Its kind's marker beside it is gone.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    MarkerGone,
    /// Its path now resolves elsewhere, or out of its checkout.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    Moved,
    /// The image is tagged or the volume is used again.
    NoLongerDangling,
    /// The container is running again, or gone.
    NoLongerStopped,
    /// `git worktree prune` would now drop something else.
    Prune,
    /// The workspace's checkout, branch, or merged pull request changed.
    Workspace,
    // keep-sorted end
}

/// Why an item was not removed.
#[derive(Debug)]
pub(crate) enum Reason {
    // keep-sorted start
    /// Another worktree removal is waiting on the daemon; try again once
    /// it is answered.
    Busy,
    /// Cancelled before its turn.
    Cancelled,
    Changed(Changed),
    /// A check or the removal itself failed.
    Failed(Error),
    /// The user is in that workspace now.
    Focused,
    /// One of `merged_cleanup`'s refusals.
    Kept(Skip),
    /// The window is not on this machine's daemon.
    NotLocal,
    /// Removing a cache is not supported on this platform.
    #[cfg_attr(
        unix,
        expect(dead_code, reason = "only made where caches cannot be deleted")
    )]
    Unsupported,
    // keep-sorted end
}

#[derive(Debug)]
pub(crate) struct Skipped {
    pub(crate) item: Item,
    pub(crate) reason: Reason,
}

/// A workspace worktree to probe and then ask the daemon to remove, with
/// the candidate and the daemon boot it was selected under.
#[derive(Clone, Debug)]
pub(crate) struct WorkspaceJob {
    boot_id: String,
    candidate: Candidate,
    item: Item,
}

impl WorkspaceJob {
    pub(crate) fn item(&self) -> &Item {
        &self.item
    }

    /// The workspace's ID under the boot it was selected in.
    pub(crate) fn workspace(&self) -> &str {
        &self.candidate.workspace
    }

    /// What this job becomes once the daemon was asked, as `request`, on
    /// the connection `connection` (selection epoch and generation).
    pub(crate) fn requested(&self, connection: (u64, u64), request: String) -> Requested {
        Requested {
            boot_id: self.boot_id.clone(),
            connection,
            item: self.item.clone(),
            request,
            workspace: self.candidate.workspace.clone(),
        }
    }
}

/// The items to remove. Built on the UI thread, where the snapshot and the
/// pull request cache are, then handed to [`remove`].
#[derive(Debug, Default)]
pub(crate) struct Selection {
    items: Vec<Item>,
    skipped: Vec<Skipped>,
    workspaces: Vec<WorkspaceJob>,
}

impl Selection {
    /// `snapshot` must be the local daemon's; `pull_request` reads the
    /// cache, as for `merged_cleanup::candidates`. A workspace whose merged
    /// pull request is not the scanned one is skipped now.
    pub(crate) fn new<R: Deref<Target = PullRequest>>(
        items: impl IntoIterator<Item = Item>,
        snapshot: &ClientShellSnapshot,
        pull_request: impl Fn(&Input) -> Option<R>,
    ) -> Self {
        let mut selection = Self::default();
        for item in items {
            let Target::Workspace(tree) = item.target() else {
                selection.items.push(item);
                continue;
            };
            let found = merged_cleanup::candidates(snapshot, &pull_request).find(|candidate| {
                candidate.workspace == tree.workspace && Some(candidate.number) == tree.number
            });
            match found {
                Some(candidate) => selection.workspaces.push(WorkspaceJob {
                    boot_id: snapshot.boot_id.clone(),
                    candidate,
                    item,
                }),
                None => selection.skipped.push(Skipped {
                    item,
                    reason: Reason::Changed(Changed::Workspace),
                }),
            }
        }
        selection
    }

    #[cfg(test)]
    pub(crate) fn items(&self) -> &[Item] {
        &self.items
    }

    #[cfg(test)]
    pub(crate) fn skipped(&self) -> &[Skipped] {
        &self.skipped
    }

    #[cfg(test)]
    pub(crate) fn workspaces(&self) -> &[WorkspaceJob] {
        &self.workspaces
    }
}

/// Which item is about to go: `done` of `total`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Progress {
    pub(crate) done: usize,
    pub(crate) item: Item,
    pub(crate) total: usize,
}

/// Bytes removed. Not `exact` when a size was a lower bound or unknown, or
/// came from Docker, whose images share layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Freed {
    pub(crate) bytes: u64,
    pub(crate) exact: bool,
}

impl Default for Freed {
    fn default() -> Self {
        Self {
            bytes: 0,
            exact: true,
        }
    }
}

impl Freed {
    fn add(&mut self, bytes: Option<u64>, exact: bool) {
        self.bytes = self.bytes.saturating_add(bytes.unwrap_or_default());
        self.exact &= exact && bytes.is_some();
    }
}

/// A workspace job with what its probe found, for the window to decide and
/// send at once.
#[derive(Debug)]
pub(crate) struct Probed {
    pub(crate) job: WorkspaceJob,
    pub(crate) report: crate::Result<merged_cleanup::Report>,
    /// The workspace's input still resolves to the checkout the scan
    /// sized, compared as canonical paths.
    pub(crate) same_checkout: bool,
}

/// A workspace the window did not send, handed back with why. After
/// [`Reason::Busy`] it may be probed and sent again later.
#[derive(Debug)]
pub(crate) struct Refused {
    pub(crate) job: WorkspaceJob,
    pub(crate) reason: Reason,
}

/// Check `job`'s checkout with `merged_cleanup`'s probe, right before its
/// send: a result that waited behind another removal is stale, so probe
/// again rather than sending on it. Blocking: run off the UI thread.
pub(crate) fn probe_workspace(job: WorkspaceJob, cancelled: &AtomicBool) -> Probed {
    let report = merged_cleanup::probe(&job.candidate.input, cancelled);
    let same_checkout = same_checkout(&job, cancelled);
    Probed {
        job,
        report,
        same_checkout,
    }
}

/// Whether `job`'s input resolves now to the checkout the scan found. A
/// path that cannot be resolved is not the same one.
fn same_checkout(job: &WorkspaceJob, cancelled: &AtomicBool) -> bool {
    let Target::Workspace(tree) = job.item.target() else {
        return false;
    };
    let stop = || cancelled.load(Ordering::Relaxed);
    let now = crate::pull_request::local_checkout(
        &job.candidate.input,
        Instant::now() + CHECKOUT_DEADLINE,
        &stop,
    );
    let canonical = |path: &std::path::Path| std::fs::canonicalize(path).ok();
    match (tree.path.as_deref().and_then(canonical), now) {
        (Some(scanned), Ok(now)) => canonical(std::path::Path::new(&now)) == Some(scanned),
        _ => false,
    }
}

#[derive(Debug, Default)]
pub(crate) struct Outcome {
    pub(crate) done: Vec<Item>,
    /// What `done` freed; workspace worktrees are never counted here.
    pub(crate) freed: Freed,
    pub(crate) skipped: Vec<Skipped>,
    /// Workspace worktrees still to send, in selection order, one at a
    /// time: each through [`probe_workspace`] and then the window's
    /// `request_cleanup_removal`.
    pub(crate) workspaces: Vec<WorkspaceJob>,
}

/// A `worktree.remove` the daemon was asked for. Queued is not done: the
/// workspace is removed once [`confirmed`] says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Requested {
    pub(crate) boot_id: String,
    /// Selection epoch and connection generation: request IDs restart with
    /// each connection.
    pub(crate) connection: (u64, u64),
    pub(crate) item: Item,
    /// The request's ID, which the daemon's answer carries.
    pub(crate) request: String,
    pub(crate) workspace: String,
}

/// Whether `snapshot` shows the request done: `Some(true)` once the
/// workspace is gone, `Some(false)` while it is there, and `None` under
/// another daemon boot, whose workspace IDs say nothing about this one.
pub(crate) fn confirmed(requested: &Requested, snapshot: &ClientShellSnapshot) -> Option<bool> {
    (snapshot.boot_id == requested.boot_id).then(|| {
        !snapshot
            .workspaces
            .iter()
            .any(|workspace| workspace.workspace_id == requested.workspace)
    })
}

/// Decide a probed workspace again just before sending, against the live
/// `snapshot` and the candidate the live cache gives it now. Only
/// `merged_cleanup`'s `Remove` passes, so an archive script never does.
pub(crate) fn verdict(
    job: &WorkspaceJob,
    report: crate::Result<merged_cleanup::Report>,
    same_checkout: bool,
    snapshot: &ClientShellSnapshot,
    live: Option<&Candidate>,
) -> Result<Candidate, Reason> {
    if snapshot.boot_id != job.boot_id {
        return Err(Reason::Changed(Changed::Boot));
    }
    if !same_checkout || live != Some(&job.candidate) {
        return Err(Reason::Changed(Changed::Workspace));
    }
    let Some(workspace) = snapshot
        .workspaces
        .iter()
        .find(|workspace| workspace.workspace_id == job.candidate.workspace)
    else {
        return Err(Reason::Changed(Changed::Gone));
    };
    if snapshot.focused_workspace_id.as_deref() == Some(job.candidate.workspace.as_str()) {
        return Err(Reason::Focused);
    }
    let report = report.map_err(|error| Reason::Failed(Error::Probe(Box::new(error))))?;
    match merged_cleanup::decide(&job.candidate, &report, workspace, false) {
        Ok(Action::Remove) => Ok(job.candidate.clone()),
        // Never returned when not focused; refused rather than sent.
        Ok(Action::Ask) => Err(Reason::Focused),
        Err(skip) => Err(Reason::Kept(skip)),
    }
}

macro_rules! destructive {
    ($($name:ident => |$host:pat_param, $target:pat_param| $args:expr,)*) => {
        /// Every command that removes something, declared once so a test
        /// can read them all.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum Command {
            $($name,)*
        }

        impl Command {
            #[cfg(test)]
            pub(super) const ALL: &[Self] = &[$(Self::$name,)*];

            /// Its arguments for `host` (Docker) or the repository (Git),
            /// acting on `target`.
            pub(super) fn args(self, host: &str, target: &str) -> Vec<String> {
                match self {
                    $(Self::$name => {
                        let ($host, $target) = (host, target);
                        strings(&$args)
                    })*
                }
            }
        }
    };
}

destructive! {
    BuilderPrune => |host, _| ["--host", host, "builder", "prune", "-f"],
    ContainerRm => |host, id| ["--host", host, "container", "rm", id],
    ImageRm => |host, id| ["--host", host, "image", "rm", id],
    VolumeRm => |host, name| ["--host", host, "volume", "rm", name],
    WorktreePrune => |repo, _| git_args(repo, &["worktree", "prune", "--verbose"]),
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

/// The programs and environment removal runs with.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tools<'a> {
    pub(super) docker: &'a OsStr,
    pub(super) environment: Environment<'a>,
}

/// Remove `selection` in order, checking each item again first, and hand
/// back its workspace worktrees for the window to send. Blocking and minutes long: run it on a thread of
/// its own. `cancelled` stops it between items; a deletion already running
/// finishes.
pub(crate) fn remove(
    selection: Selection,
    cancelled: &AtomicBool,
    progress: impl FnMut(Progress),
) -> Outcome {
    let docker_host = std::env::var("DOCKER_HOST").ok();
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let tools = Tools {
        docker: OsStr::new("docker"),
        environment: Environment {
            docker_host: docker_host.as_deref(),
            runtime_dir: runtime_dir.as_deref(),
        },
    };
    remove_with(selection, tools, cancelled, progress)
}

/// [`remove`] with `tools`.
pub(super) fn remove_with(
    selection: Selection,
    tools: Tools<'_>,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> Outcome {
    let Selection {
        items,
        skipped,
        workspaces,
    } = selection;
    let mut outcome = Outcome {
        skipped,
        ..Outcome::default()
    };
    let total = items.len();
    let mut remover = Remover {
        containers: None,
        endpoint: None,
        images: None,
        tools,
        volumes: None,
    };
    for (done, item) in items.into_iter().enumerate() {
        progress(Progress {
            done,
            item: item.clone(),
            total,
        });
        if cancelled.load(Ordering::Relaxed) {
            outcome.skipped.push(Skipped {
                item,
                reason: Reason::Cancelled,
            });
            continue;
        }
        match remover.remove(&item) {
            Ok(()) => {
                let (bytes, exact) = freed(item.target());
                outcome.freed.add(bytes, exact);
                outcome.done.push(item);
            }
            Err(reason) => outcome.skipped.push(Skipped { item, reason }),
        }
    }
    if cancelled.load(Ordering::Relaxed) {
        outcome
            .skipped
            .extend(workspaces.into_iter().map(|job| Skipped {
                item: job.item,
                reason: Reason::Cancelled,
            }));
    } else {
        outcome.workspaces = workspaces;
    }
    outcome
}

/// What removing `target` frees, and whether that size is exact.
fn freed(target: &Target) -> (Option<u64>, bool) {
    match target {
        Target::BuildCache { size, .. } => (Some(*size), false),
        Target::Cache(cache) => (
            Some(cache.size.bytes()),
            matches!(cache.size, CacheSize::Exact(_)),
        ),
        Target::Container { .. } => (None, false),
        Target::Image { image, .. } => (image.size, false),
        Target::Prune(_) => (Some(0), true),
        Target::Volume { volume, .. } => (volume.size, false),
        Target::Workspace(_) => (Some(0), true),
    }
}

/// How old a listing of dangling images, stopped containers or unused
/// volumes may be when an item is checked against it. The daemon itself
/// refuses to remove a running container, a volume in use, or an image a
/// container uses without `--force`, which no command passes, and each image
/// has its tags read again just before; listing again for every item made a
/// removal of thousands take minutes.
pub(super) const RELIST: Duration = Duration::from_secs(5);

/// One removal run's state: the Docker endpoint, resolved once, and the
/// latest listings.
struct Remover<'a> {
    containers: Option<Listed>,
    endpoint: Option<Result<Endpoint, docker::Unavailable>>,
    images: Option<Listed>,
    tools: Tools<'a>,
    volumes: Option<Listed>,
}

/// What a listing held, and when it was read.
pub(super) struct Listed {
    at: Instant,
    names: HashSet<String>,
}

/// Whether `name` is in `listed`, which `list` reads again once it is
/// [`RELIST`] old.
pub(super) fn listed(
    listed: &mut Option<Listed>,
    name: &str,
    now: Instant,
    list: impl FnOnce() -> Result<HashSet<String>, Reason>,
) -> Result<bool, Reason> {
    let fresh = listed
        .as_ref()
        .is_some_and(|listed| now.duration_since(listed.at) < RELIST);
    if !fresh {
        *listed = Some(Listed {
            at: now,
            names: list()?,
        });
    }
    Ok(listed
        .as_ref()
        .is_some_and(|listed| listed.names.contains(name)))
}

impl Remover<'_> {
    fn remove(&mut self, item: &Item) -> Result<(), Reason> {
        match item.target() {
            Target::BuildCache { host, .. } => {
                self.pin(host)?;
                self.docker(Command::BuilderPrune, host, "", "prune the builder cache")
            }
            Target::Cache(cache) => remove_cache(cache),
            Target::Container { container, host } => {
                self.pin(host)?;
                let tools = self.tools;
                let stopped = listed(&mut self.containers, &container.id, Instant::now(), || {
                    let listed = list(
                        tools,
                        &docker::containers_args(host),
                        "list stopped containers",
                    )?;
                    Ok(docker::parse_containers(&listed, chrono::Utc::now())
                        .into_iter()
                        .map(|stopped| stopped.id)
                        .collect())
                })?;
                if !stopped {
                    return Err(Reason::Changed(Changed::NoLongerStopped));
                }
                self.docker(
                    Command::ContainerRm,
                    host,
                    &container.id,
                    "remove a container",
                )
            }
            Target::Image { host, image } => {
                self.pin(host)?;
                // `image rm` of an image tagged since the scan would delete
                // a named image: it must still be dangling, and have no tag
                // just before. Docker has no removal that refuses a tagged
                // image by itself: one tagged between this check and the
                // removal is still deleted.
                let tools = self.tools;
                let dangling = listed(&mut self.images, &image.id, Instant::now(), || {
                    let listed = list(tools, &docker::images_args(host), "list dangling images")?;
                    Ok(docker::parse_names(&listed).into_iter().collect())
                })?;
                if !dangling {
                    return Err(Reason::Changed(Changed::NoLongerDangling));
                }
                if !docker::valid_name(&image.id) {
                    return Err(Reason::Changed(Changed::Gone));
                }
                let tags = list(
                    self.tools,
                    &docker::image_tags_args(host, &image.id),
                    "check an image's tags",
                )?;
                if tags.trim() != "0" {
                    return Err(Reason::Changed(Changed::NoLongerDangling));
                }
                self.docker(Command::ImageRm, host, &image.id, "remove an image")
            }
            Target::Prune(prune) => prune_worktrees(prune),
            Target::Volume { host, volume } => {
                self.pin(host)?;
                let tools = self.tools;
                let unused = listed(&mut self.volumes, &volume.name, Instant::now(), || {
                    let listed = list(tools, &docker::volumes_args(host), "list unused volumes")?;
                    Ok(docker::parse_names(&listed).into_iter().collect())
                })?;
                if !unused {
                    return Err(Reason::Changed(Changed::NoLongerDangling));
                }
                self.docker(Command::VolumeRm, host, &volume.name, "remove a volume")
            }
            // A workspace is never in `items`; `Selection` sets it apart.
            Target::Workspace(_) => Err(Reason::Changed(Changed::Workspace)),
        }
    }

    /// Refuses unless Docker still resolves to the scanned local `host`.
    fn pin(&mut self, host: &str) -> Result<(), Reason> {
        let tools = self.tools;
        let endpoint = self
            .endpoint
            .get_or_insert_with(|| docker::resolve(tools.docker, tools.environment));
        match endpoint {
            Ok(Endpoint::Local(resolved)) if resolved == host => Ok(()),
            _ => Err(Reason::Changed(Changed::Endpoint)),
        }
    }

    fn docker(
        &self,
        command: Command,
        host: &str,
        target: &str,
        operation: &'static str,
    ) -> Result<(), Reason> {
        if !target.is_empty() && !docker::valid_name(target) {
            return Err(Reason::Changed(Changed::Gone));
        }
        run(
            "docker",
            self.tools.docker,
            &command.args(host, target),
            &[("LC_ALL", "C")],
            operation,
        )
        .map_err(|error| Reason::Failed(Error::Command(Box::new(error))))
    }
}

/// A Docker listing's output, as a check before removing.
fn list(tools: Tools<'_>, args: &[String], operation: &'static str) -> Result<String, Reason> {
    docker::listing(tools.docker, args, operation)
        .map_err(|error| Reason::Failed(Error::Check(Box::new(error))))
}

/// Runs a removal command to its end, which must succeed.
fn run(
    name: &'static str,
    program: &OsStr,
    args: &[String],
    env: &[(&str, &str)],
    operation: &'static str,
) -> Result<(), ScanError> {
    let output = crate::process::run_bounded(
        program,
        args,
        env.iter().copied(),
        "",
        REMOVE_TIMEOUT,
        MAX_OUTPUT,
    )
    .map_err(|source| ScanError::Run {
        program: name,
        operation,
        source,
    })?;
    if !output.status.success() {
        return Err(ScanError::Failed {
            program: name,
            operation,
            details: crate::process::complaint(&output.stderr),
        });
    }
    Ok(())
}

/// Prune one repository's worktree metadata, only while Git would drop
/// exactly what was previewed.
fn prune_worktrees(prune: &Prune) -> Result<(), Reason> {
    let now = prune_preview(&prune.repo)
        .map_err(|error| Reason::Failed(Error::Check(Box::new(error))))?;
    let mut previewed = prune.entries.clone();
    let mut current = now.entries;
    previewed.sort();
    current.sort();
    if previewed != current {
        return Err(Reason::Changed(Changed::Prune));
    }
    run(
        "git",
        OsStr::new("git"),
        &Command::WorktreePrune.args(&prune.repo, ""),
        &[("LC_ALL", "C"), ("GIT_OPTIONAL_LOCKS", "0")],
        "prune worktrees",
    )
    .map_err(|error| Reason::Failed(Error::Command(Box::new(error))))
}

/// Delete a cache after checking, in this order: the path is a directory
/// and not a link, the checkout still resolves to the scanned root, the path
/// resolves to itself under it, its kind's marker is still beside it, and
/// Git still ignores it and tracks nothing in it. The paths are resolved
/// once more right before the delete, and the checked canonical path is what
/// is deleted.
#[cfg(unix)]
fn remove_cache(cache: &Cache) -> Result<(), Reason> {
    use super::caches::{git_allows, kind_of};
    use std::{fs, io::ErrorKind};
    let read = |path: &PathBuf, source: std::io::Error| {
        if source.kind() == ErrorKind::NotFound {
            Reason::Changed(Changed::Gone)
        } else {
            Reason::Failed(Error::Read {
                path: path.clone(),
                source,
            })
        }
    };
    let meta = fs::symlink_metadata(&cache.path).map_err(|source| read(&cache.path, source))?;
    if meta.file_type().is_symlink() {
        return Err(Reason::Changed(Changed::Link));
    }
    if !meta.is_dir() {
        return Err(Reason::Changed(Changed::Gone));
    }
    let root = fs::canonicalize(&cache.root).map_err(|source| read(&cache.root, source))?;
    let path = fs::canonicalize(&cache.path).map_err(|source| read(&cache.path, source))?;
    if root != cache.root || path != cache.path || !path.starts_with(&root) || path == root {
        return Err(Reason::Changed(Changed::Moved));
    }
    let (Some(parent), Some(name)) = (path.parent(), path.file_name().and_then(OsStr::to_str))
    else {
        return Err(Reason::Changed(Changed::Moved));
    };
    if kind_of(parent, name) != Some(cache.kind) {
        return Err(Reason::Changed(Changed::MarkerGone));
    }
    let (Some(root_text), Some(relative)) = (
        root.to_str(),
        path.strip_prefix(&root).ok().and_then(|path| path.to_str()),
    ) else {
        return Err(Reason::Changed(Changed::Moved));
    };
    let allowed = git_allows(root_text, &[relative])
        .map_err(|error| Reason::Failed(Error::Check(Box::new(error))))?;
    if !allowed.contains(&relative) {
        return Err(Reason::Changed(Changed::GitKeeps));
    }
    // Git took a while: resolve again just before deleting.
    let still = |at: &PathBuf, was: &PathBuf| fs::canonicalize(at).ok().as_ref() == Some(was);
    if !still(&cache.root, &root) || !still(&cache.path, &path) {
        return Err(Reason::Changed(Changed::Moved));
    }
    // `remove_dir_all` unlinks a link at `path` itself and links inside the
    // tree without following them. A parent directory swapped for a link
    // after the check above is still followed: the checks narrow that
    // window, they cannot close it.
    fs::remove_dir_all(&path).map_err(|source| Reason::Failed(Error::Delete { path, source }))
}

/// Deleting caches is only proven on Unix, where `remove_dir_all` never
/// follows a link; elsewhere it is refused rather than attempted.
#[cfg(not(unix))]
fn remove_cache(_: &Cache) -> Result<(), Reason> {
    Err(Reason::Unsupported)
}
