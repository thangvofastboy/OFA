//! Removing one item at a time on this machine: Docker leftovers, caches,
//! and worktree metadata, each checked again just before it goes.

use super::{
    Changed, Error, Freed, Item, Message, Outcome, Reason, Selection, Skipped, Target,
    outcome::command_line,
};
use crate::cleanup::{
    Error as ScanError, ItemKind, MAX_OUTPUT, Size,
    caches::Cache,
    docker::{self, Endpoint, Environment},
    git_args, git_command,
    worktrees::{Prune, prune_preview},
};
use std::{
    collections::HashSet,
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Child,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// How long one removal command may take; pruning the builder cache can
/// take minutes.
const REMOVE_TIMEOUT: Duration = Duration::from_secs(600);

macro_rules! destructive {
    ($($(#[$meta:meta])* $name:ident => |$host:pat_param, $target:pat_param| $args:expr,)*) => {
        /// Every command that removes or stops something, declared once so
        /// a test can read them all.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(in crate::cleanup) enum Command {
            $($(#[$meta])* $name,)*
        }

        impl Command {
            #[cfg(test)]
            pub(in crate::cleanup) const ALL: &[Self] = &[$(Self::$name,)*];

            /// Its arguments for `host` (Docker) or the repository (Git),
            /// acting on `target`.
            pub(in crate::cleanup) fn args(self, host: &str, target: &str) -> Vec<String> {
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
    // No `-t`: the daemon's default (the container's `StopTimeout`) applies.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux stops containers
    ContainerStop => |host, id| ["--host", host, "container", "stop", id],
    ImageRm => |host, id| ["--host", host, "image", "rm", id],
    VolumeRm => |host, name| ["--host", host, "volume", "rm", name],
    WorktreePrune => |repo, _| git_args(repo, &["worktree", "prune", "--verbose"]),
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

/// The programs and environment removal runs with.
#[derive(Clone, Copy, Debug)]
pub(in crate::cleanup) struct Tools<'a> {
    pub(in crate::cleanup) docker: &'a OsStr,
    pub(in crate::cleanup) environment: Environment<'a>,
    pub(in crate::cleanup) system: Privileged<'a>,
}

/// Where the administrator's programs are looked up, and how one running
/// past its time is asked to end.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux has system groups
pub(in crate::cleanup) struct Privileged<'a> {
    /// Refused (`EPERM`) once the command belongs to root; it is then
    /// waited on to its end.
    pub(in crate::cleanup) kill: fn(&mut Child) -> std::io::Result<()>,
    /// Each absolute program path is looked up under it.
    pub(in crate::cleanup) root: &'a Path,
    pub(in crate::cleanup) timeout: Duration,
}

impl Privileged<'static> {
    /// The machine itself. Under test it is a path that does not exist, so
    /// no test can reach the real pkexec even through the live removal.
    fn live() -> Self {
        #[cfg(not(test))]
        let root = Path::new("/");
        #[cfg(test)]
        let root = Path::new("/nonexistent/ofa-test-root");
        Self {
            kill: crate::process::end,
            root,
            timeout: REMOVE_TIMEOUT,
        }
    }
}

/// Remove `selection` in order, checking each item again first, and hand
/// back its workspace worktrees for the window to send. Blocking and minutes long: run it on a thread of
/// its own. `cancelled` stops it between items; a deletion already running
/// finishes.
pub(super) fn remove(
    selection: Selection,
    cancelled: &AtomicBool,
    progress: impl FnMut(Message),
) -> Outcome {
    let docker_host = std::env::var("DOCKER_HOST").ok();
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let tools = Tools {
        docker: OsStr::new("docker"),
        environment: Environment {
            docker_host: docker_host.as_deref(),
            runtime_dir: runtime_dir.as_deref(),
        },
        system: Privileged::live(),
    };
    remove_with(selection, tools, cancelled, progress)
}

/// [`remove`] with `tools`.
pub(in crate::cleanup) fn remove_with(
    selection: Selection,
    tools: Tools<'_>,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(Message),
) -> Outcome {
    let Selection {
        items,
        remember_polkit,
        skipped,
        workspaces,
        ..
    } = selection;
    let mut outcome = Outcome {
        skipped,
        ..Outcome::default()
    };
    // What runs as the administrator goes after everything in process.
    let (system, items): (Vec<Item>, Vec<Item>) = items
        .into_iter()
        .partition(|item| matches!(item.target(), Target::System(_)));
    let total = items.len() + system.len();
    let local = items.len();
    let mut remover = Remover {
        cancelled,
        containers: None,
        endpoint: None,
        images: None,
        tools,
        volumes: None,
    };
    for (done, item) in items.into_iter().enumerate() {
        progress(Message::Next {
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
        let removed = remover.remove(&item, &mut |command| {
            progress(Message::Running {
                command,
                item: item.clone(),
            });
        });
        match removed {
            Ok(()) => {
                let freed = freed(item.target());
                outcome.record(item, freed);
            }
            Err(reason) => outcome.skipped.push(Skipped { item, reason }),
        }
    }
    remove_system(
        system,
        (local, total),
        tools.system,
        remember_polkit,
        cancelled,
        &mut progress,
        &mut outcome,
    );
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

/// What removing `target` frees, by the scan's sizes. Docker's are lower
/// bounds, as images share layers.
pub(in crate::cleanup) fn freed(target: &Target) -> Freed {
    let inexact = |bytes| Size {
        bytes,
        exact: false,
    };
    let size = match target {
        Target::BuildCache { size, .. } => Some(inexact(*size)),
        Target::Cache(cache) => Some(cache.size.into()),
        // A stop frees nothing it can measure.
        Target::Container { .. } | Target::Running { .. } => None,
        // `size_bound` makes it an upper bound: another hard link may keep
        // a file's blocks.
        Target::Home(entry) => Some(entry.size.into()),
        Target::Image { image, .. } => image.size.map(inexact),
        Target::Prune(_) | Target::Workspace(_) => Some(Size {
            bytes: 0,
            exact: true,
        }),
        Target::Remote(item) => Some(item.size()),
        Target::System(entry) => entry.size(),
        Target::Volume { volume, .. } => volume.size.map(inexact),
    };
    Freed::of(ItemKind::of(target), size)
}

/// How old a listing of dangling images, stopped containers or unused
/// volumes may be when an item is checked against it. The daemon itself
/// refuses to remove a running container, a volume in use, or an image a
/// container uses without `--force`, which no command passes, and each image
/// has its tags read again just before; listing again for every item made a
/// removal of thousands take minutes.
pub(in crate::cleanup) const RELIST: Duration = Duration::from_secs(5);

/// One removal run's state: the Docker endpoint, resolved once, and the
/// latest listings.
struct Remover<'a> {
    cancelled: &'a AtomicBool,
    containers: Option<Listed>,
    endpoint: Option<Result<Endpoint, docker::Unavailable>>,
    images: Option<Listed>,
    tools: Tools<'a>,
    volumes: Option<Listed>,
}

/// What a listing held, and when it was read.
pub(in crate::cleanup) struct Listed {
    at: Instant,
    names: HashSet<String>,
}

/// Whether `name` is in `listed`, which `list` reads again once it is
/// [`RELIST`] old.
pub(in crate::cleanup) fn listed(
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
    /// Removes `item`, telling `running` each program's line just before
    /// it runs and `None` once it returned.
    fn remove(
        &mut self,
        item: &Item,
        running: &mut impl FnMut(Option<String>),
    ) -> Result<(), Reason> {
        match item.target() {
            Target::BuildCache { host, .. } => {
                self.pin(host)?;
                self.docker(
                    Command::BuilderPrune,
                    host,
                    "",
                    "prune the builder cache",
                    running,
                )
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
                    running,
                )
            }
            Target::Home(entry) => remove_home(entry, self.cancelled),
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
                self.docker(
                    Command::ImageRm,
                    host,
                    &image.id,
                    "remove an image",
                    running,
                )
            }
            Target::Prune(prune) => prune_worktrees(prune, running),
            // An SSH device's path must never reach this machine's file system.
            Target::Remote(_) => Err(Reason::WrongDevice),
            Target::Running { host, unit } => {
                self.pin(host)?;
                stop_unit(unit, host, self.tools.docker, self.cancelled, running)
            }
            // Set apart before the loop: `remove_system` runs them last.
            Target::System(_) => Err(Reason::Unsupported),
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
                self.docker(
                    Command::VolumeRm,
                    host,
                    &volume.name,
                    "remove a volume",
                    running,
                )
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
        running: &mut impl FnMut(Option<String>),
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
            running,
        )
        .map_err(|error| Reason::Failed(Error::Command(Box::new(error))))
    }
}

/// A Docker listing's output, as a check before removing.
fn list(tools: Tools<'_>, args: &[String], operation: &'static str) -> Result<String, Reason> {
    docker::listing(tools.docker, args, operation)
        .map_err(|error| Reason::Failed(Error::Check(Box::new(error))))
}

/// Runs a removal command to its end, which must succeed, telling
/// `running` its line, under `name`, first, and `None` once it returned,
/// whether it succeeded or not.
pub(super) fn run(
    name: &'static str,
    program: &OsStr,
    args: &[String],
    env: &[(&str, &str)],
    operation: &'static str,
    running: &mut impl FnMut(Option<String>),
) -> Result<(), ScanError> {
    let mut command = std::process::Command::new(program);
    command
        .args(args)
        .envs(env.iter().copied())
        .current_dir(std::env::temp_dir());
    run_command(name, command, args, operation, running)
}

/// [`run`] of a `command` the caller built, shown as `name` and `args`.
fn run_command(
    name: &'static str,
    command: std::process::Command,
    args: &[String],
    operation: &'static str,
    running: &mut impl FnMut(Option<String>),
) -> Result<(), ScanError> {
    running(Some(command_line(name, args)));
    let output = crate::process::run_command(command, "", REMOVE_TIMEOUT, MAX_OUTPUT);
    running(None);
    let output = output.map_err(|source| ScanError::Run {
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
fn prune_worktrees(prune: &Prune, running: &mut impl FnMut(Option<String>)) -> Result<(), Reason> {
    let now = prune_preview(&prune.repo)
        .map_err(|error| Reason::Failed(Error::Check(Box::new(error))))?;
    let mut previewed = prune.entries.clone();
    let mut current = now.entries;
    previewed.sort();
    current.sort();
    if previewed != current {
        return Err(Reason::Changed(Changed::Prune));
    }
    let args = Command::WorktreePrune.args(&prune.repo, "");
    run_command("git", git_command(&args), &args, "prune worktrees", running)
        .map_err(|error| Reason::Failed(Error::Command(Box::new(error))))
}

/// Delete a cache after checking, in this order: the path is a directory
/// and not a link, the checkout still resolves to the scanned root, the path
/// resolves to itself under it, and its kind's marker is still beside it.
/// Then the nearest repository is found again, never the home folder or
/// above it: in one, Git must still ignore the path and track nothing in it;
/// outside any, the scan must have found it outside one too, and its kind
/// must be trusted on its marker alone. The paths are resolved once more
/// right before the delete, and the checked canonical path is what is
/// deleted.
#[cfg(unix)]
fn remove_cache(cache: &Cache) -> Result<(), Reason> {
    // shortcut: only Linux reads a mount table, other Unixes delete without
    // that check; add one there if caches are ever offered on them.
    #[cfg(target_os = "linux")]
    let mounts = |path: &Path| {
        use crate::cleanup::home::mounts::{MOUNTINFO, read_mountinfo};
        super::home::refuse_mounts(path, read_mountinfo(MOUNTINFO))
    };
    #[cfg(not(target_os = "linux"))]
    let mounts = |_: &Path| Ok(());
    remove_cache_with(cache, mounts)
}

/// [`remove_cache`], refusing what `mounts` refuses: a path holding a mount
/// point, whose files `remove_dir_all` would delete on that other disk.
#[cfg(unix)]
pub(in crate::cleanup) fn remove_cache_with(
    cache: &Cache,
    mounts: impl FnOnce(&Path) -> Result<(), Reason>,
) -> Result<(), Reason> {
    use crate::cleanup::caches::{home_dir, kind_of, repo_allows, repo_top};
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
    // A dotfiles repository at the home folder often ignores everything,
    // so it never counts; the scan's walk judged the same way.
    match repo_top(&path, home_dir().as_deref()) {
        Some(top) => {
            let Some(relative) = path.strip_prefix(&top).ok().and_then(|path| path.to_str()) else {
                return Err(Reason::Changed(Changed::Moved));
            };
            let allowed = repo_allows(&top, &[relative])
                .map_err(|error| Reason::Failed(Error::Check(Box::new(error))))?;
            if !allowed.contains(&relative) {
                return Err(Reason::Changed(Changed::GitKeeps));
            }
        }
        None if cache.outside_repo && cache.kind.outside_repo() => {}
        None => return Err(Reason::Changed(Changed::MarkerGone)),
    }
    // Git took a while: resolve again just before deleting.
    let still = |at: &PathBuf, was: &PathBuf| fs::canonicalize(at).ok().as_ref() == Some(was);
    if !still(&cache.root, &root) || !still(&cache.path, &path) {
        return Err(Reason::Changed(Changed::Moved));
    }
    mounts(&path)?;
    // `remove_dir_all` unlinks a link at `path` itself and links inside the
    // tree without following them. A parent directory swapped for a link
    // after the check above is still followed: the checks narrow that
    // window, they cannot close it.
    fs::remove_dir_all(&path).map_err(|source| Reason::Failed(Error::Delete { path, source }))
}

#[cfg(target_os = "linux")]
use super::home::remove as remove_home;

#[cfg(target_os = "linux")]
use super::system::remove as remove_system;

#[cfg(target_os = "linux")]
use super::stop::stop as stop_unit;

/// Running containers are only listed, and stopped, on Linux.
#[cfg(not(target_os = "linux"))]
fn stop_unit(
    _: &crate::cleanup::RunningUnit,
    _: &str,
    _: &OsStr,
    _: &AtomicBool,
    _: &mut impl FnMut(Option<String>),
) -> Result<(), Reason> {
    Err(Reason::Unsupported)
}

/// The system groups are only offered, and removed, on Linux.
#[cfg(not(target_os = "linux"))]
fn remove_system(
    items: Vec<Item>,
    _: (usize, usize),
    _: Privileged<'_>,
    _: bool,
    _: &AtomicBool,
    _: &mut impl FnMut(Message),
    outcome: &mut Outcome,
) {
    outcome
        .skipped
        .extend(items.into_iter().map(|item| Skipped {
            item,
            reason: Reason::Unsupported,
        }));
}

/// The home groups are only scanned, and removed, on Linux.
#[cfg(not(target_os = "linux"))]
fn remove_home(_: &super::HomeEntry, _: &AtomicBool) -> Result<(), Reason> {
    Err(Reason::Unsupported)
}

/// Deleting caches is only proven on Unix, where `remove_dir_all` never
/// follows a link; elsewhere it is refused rather than attempted.
#[cfg(not(unix))]
fn remove_cache(_: &Cache) -> Result<(), Reason> {
    Err(Reason::Unsupported)
}
