//! Running containers that may no longer be in use. The scan lists and
//! inspects them read-only; grouping into units, the exclusions and the
//! criteria below are pure, so the stop's re-check can run them again.
//!
//! "Unknown" is never "unused": a listing line that does not read fails the
//! listing, a unit with a member that did not inspect is dropped, and a
//! folder that cannot be checked or a ledger that cannot be opened offers
//! nothing.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only Linux lists and stops running containers")
)]

use super::{
    DockerItems, MAX_ITEMS,
    activity::{self, Sample},
    listing, pinned,
};
use crate::cleanup::{Error, Result};
use crate::ledger::{Store, Task};
use chrono::{DateTime, Utc};
use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    path::{Component, Path, PathBuf},
    time::Duration,
};

/// The most ids one `container inspect` names.
pub(crate) const INSPECT_BATCH: usize = 100;
/// The most ids inspected one at a time after a batch failed, per scan.
pub(crate) const FALLBACK_IDS: usize = 20;
/// The most ledger roots (d) reads.
const MAX_ROOTS: usize = 200;
/// The longest `working_dir` label kept.
const MAX_PATH: usize = 4096;

/// The labels, in [`LS_TEMPLATE`]'s order after the id and names.
const LABELS: [&str; 5] = [
    "com.docker.compose.project",
    "com.docker.compose.project.working_dir",
    "ofa.keep",
    "org.testcontainers",
    "com.docker.swarm.task.id",
];

/// One tab-separated line per container. Each label is a JSON string, so a
/// tab or newline inside one cannot shift the fields; a missing label
/// prints `""`.
pub(crate) const LS_TEMPLATE: &str = "{{.ID}}\t{{.Names}}\t\
{{json (.Label \"com.docker.compose.project\")}}\t\
{{json (.Label \"com.docker.compose.project.working_dir\")}}\t\
{{json (.Label \"ofa.keep\")}}\t{{json (.Label \"org.testcontainers\")}}\t\
{{json (.Label \"com.docker.swarm.task.id\")}}";

/// What only an inspect shows. `NetworkMode` is kept for (b), which cannot
/// measure a container sharing the host's or another container's network.
/// Docker reports a paused container as running too, so `Paused` and
/// `Restarting` are read to tell it apart.
pub(crate) const INSPECT_TEMPLATE: &str = "{{.Id}}\t{{.State.Running}}\t{{.State.StartedAt}}\t\
{{.State.Pid}}\t{{.HostConfig.AutoRemove}}\t{{.HostConfig.RestartPolicy.Name}}\t\
{{.HostConfig.NetworkMode}}\t{{.Config.OpenStdin}}\t{{.State.Paused}}\t{{.State.Restarting}}";

/// The labels a running container is judged by, from the listing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Labels {
    /// `ofa.keep`, set to anything but `false`.
    pub(crate) keep: bool,
    /// `com.docker.compose.project`.
    pub(crate) project: Option<String>,
    /// `com.docker.swarm.task.id` is set: the swarm restarts it.
    pub(crate) swarm: bool,
    /// `org.testcontainers`, set to anything but `false`.
    pub(crate) testcontainers: bool,
    /// `com.docker.compose.project.working_dir`, as the daemon gave it.
    pub(crate) working_dir: Option<String>,
}

/// A running container as `container ls` showed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    /// The full 64-hex id.
    pub(crate) id: String,
    pub(crate) labels: Labels,
    pub(crate) name: String,
}

/// What `container inspect` adds to a listed container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct State {
    /// `docker run --rm`: a stop would delete it.
    pub(crate) auto_remove: bool,
    pub(crate) network_mode: String,
    pub(crate) open_stdin: bool,
    pub(crate) pid: u32,
    pub(crate) restart_policy: String,
    pub(crate) started_at: DateTime<Utc>,
}

/// A running container, listed and inspected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Inspected {
    pub(crate) auto_remove: bool,
    pub(crate) id: String,
    pub(crate) labels: Labels,
    pub(crate) name: String,
    pub(crate) network_mode: String,
    pub(crate) open_stdin: bool,
    pub(crate) pid: u32,
    pub(crate) restart_policy: String,
    pub(crate) started_at: DateTime<Utc>,
}

/// One compose project, keyed by its name and folder, or one container
/// without a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unit {
    pub(crate) containers: Vec<Inspected>,
    pub(crate) project: Option<String>,
    pub(crate) working_dir: Option<String>,
}

/// The user's limits for the running containers offered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunningPolicy {
    /// (b): quiet for at least this many awake hours.
    pub(crate) idle_hours: u64,
    /// Container or compose project names never offered.
    pub(crate) keep: Vec<String>,
    /// (c): the youngest container up at least this many days.
    pub(crate) max_uptime_days: u64,
}

impl Default for RunningPolicy {
    fn default() -> Self {
        Self {
            idle_hours: 24,
            keep: Vec::new(),
            max_uptime_days: 14,
        }
    }
}

/// Why a unit is offered, in the order the drawer shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// (a): its project folder is gone. In a Git work tree a branch switch
    /// may bring it back, so that row starts unticked.
    Orphaned {
        in_work_tree: bool,
    },
    TaskEnded,
    Idle,
    LongRunning,
}

/// What the criteria are judged against, read once per scan.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Facts<'a> {
    /// `$HOME`; without it no folder counts as gone.
    pub(crate) home: Option<&'a Path>,
    pub(crate) now: DateTime<Utc>,
    pub(crate) policy: &'a RunningPolicy,
    pub(crate) tasks: &'a TaskWorktrees,
}

/// Worktrees of OFA tasks on this machine, from the ledger.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TaskWorktrees {
    pub(crate) active: Vec<PathBuf>,
    pub(crate) terminal: Vec<PathBuf>,
}

/// Lists paused and restarting containers too, so a unit with such a
/// member is seen whole: that member inspects as not running and the unit
/// is dropped, rather than offered without it and always refused.
pub(crate) fn running_args(host: &str) -> Vec<String> {
    pinned(
        host,
        &[
            "container",
            "ls",
            "--no-trunc",
            "--filter",
            "status=running",
            "--filter",
            "status=restarting",
            "--filter",
            "status=paused",
            "--format",
            LS_TEMPLATE,
        ],
    )
}

/// Inspects at most [`INSPECT_BATCH`] of `ids`.
pub(crate) fn inspect_args(host: &str, ids: &[String]) -> Vec<String> {
    let mut args = pinned(
        host,
        &["container", "inspect", "--format", INSPECT_TEMPLATE],
    );
    args.extend(ids.iter().take(INSPECT_BATCH).cloned());
    args
}

/// Lists `unit` again before a stop: a project by its two labels, a loose
/// container by id. Paused and restarting members still count, so a set
/// that differs from the unit's ids means it changed.
pub(crate) fn recheck_args(host: &str, unit: &Unit) -> Vec<String> {
    let mut args = pinned(host, &["container", "ls", "--no-trunc"]);
    let mut filter = |value: String| args.extend(["--filter".to_owned(), value]);
    match &unit.project {
        Some(project) => {
            filter(format!("label={}={project}", LABELS[0]));
            if let Some(dir) = &unit.working_dir {
                filter(format!("label={}={dir}", LABELS[1]));
            }
        }
        None => unit
            .containers
            .iter()
            .for_each(|container| filter(format!("id={}", container.id))),
    }
    for status in ["running", "restarting", "paused"] {
        filter(format!("status={status}"));
    }
    args.extend(["--format".to_owned(), LS_TEMPLATE.to_owned()]);
    args
}

/// A full container id: 64 lowercase hex digits.
pub(crate) fn full_id(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// [`LS_TEMPLATE`] lines; `None` when any line does not read, or there are
/// more than `MAX_ITEMS` (a cut could split a stack), so a stack is never
/// judged without one of its members. Blank lines are skipped.
pub(crate) fn parse_listing(stdout: &str) -> Option<Vec<Listed>> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for line in stdout.lines().filter(|line| !line.trim().is_empty()) {
        let listed = parse_listed(line)?;
        if seen.insert(listed.id.clone()) {
            if found.len() == MAX_ITEMS {
                return None;
            }
            found.push(listed);
        }
    }
    Some(found)
}

fn parse_listed(line: &str) -> Option<Listed> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [id, name, project, working_dir, keep, testcontainers, swarm] = fields[..] else {
        return None;
    };
    if !full_id(id) {
        return None;
    }
    let label = |field: &str| -> Option<Option<String>> {
        let value: String = serde_json::from_str(field.trim()).ok()?;
        Some(Some(value).filter(|value| !value.trim().is_empty()))
    };
    let set = |value: Option<String>| {
        value.is_some_and(|value| !value.trim().eq_ignore_ascii_case("false"))
    };
    Some(Listed {
        id: id.to_owned(),
        labels: Labels {
            keep: set(label(keep)?),
            project: label(project)?.map(|project| crate::pull_request::clean(project.trim())),
            swarm: label(swarm)?.is_some(),
            testcontainers: set(label(testcontainers)?),
            working_dir: label(working_dir)?.filter(|dir| dir.len() <= MAX_PATH),
        },
        name: crate::pull_request::clean(name.trim()),
    })
}

/// [`INSPECT_TEMPLATE`] lines of running containers by id; a line that does
/// not read leaves its container uninspected.
pub(crate) fn parse_inspect(stdout: &str) -> HashMap<String, State> {
    stdout.lines().filter_map(parse_state).collect()
}

fn parse_state(line: &str) -> Option<(String, State)> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [
        id,
        running,
        started_at,
        pid,
        auto_remove,
        restart_policy,
        network_mode,
        open_stdin,
        paused,
        restarting,
    ] = fields[..]
    else {
        return None;
    };
    // Paused or restarting, it is not running as the scan means it: its
    // unit is neither offered nor stopped.
    if !full_id(id) || !flag(running)? || flag(paused)? || flag(restarting)? {
        return None;
    }
    Some((
        id.to_owned(),
        State {
            auto_remove: flag(auto_remove)?,
            network_mode: crate::pull_request::clean(network_mode.trim()),
            open_stdin: flag(open_stdin)?,
            pid: pid.trim().parse().ok()?,
            restart_policy: crate::pull_request::clean(restart_policy.trim()),
            started_at: DateTime::parse_from_rfc3339(started_at.trim())
                .ok()?
                .with_timezone(&Utc),
        },
    ))
}

/// Only Go's own spelling of a bool; anything else does not read.
fn flag(text: &str) -> Option<bool> {
    match text.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// The complete units running at `host`, and the id of every container
/// listed and not proven gone, whole unit or not. A container gone between
/// the listing and the inspect fails its batch, so a failed batch is asked
/// again one id at a time, at most [`FALLBACK_IDS`] of them. Only "No such
/// container" means gone; any other failure leaves the id uninspected, and
/// its unit is dropped.
pub(crate) fn list(
    program: &OsStr,
    host: &str,
    stop: &impl Fn() -> Result<()>,
) -> Result<(Vec<Unit>, Vec<String>)> {
    let operation = "list running containers";
    let stdout = listing(program, &running_args(host), operation)?;
    let listed = parse_listing(&stdout).ok_or(Error::Output {
        program: "docker",
        operation,
    })?;
    let ids: Vec<String> = listed.iter().map(|listed| listed.id.clone()).collect();
    let mut states = HashMap::new();
    let mut gone = HashSet::new();
    let mut fallback = FALLBACK_IDS;
    for batch in ids.chunks(INSPECT_BATCH) {
        stop()?;
        match listing(
            program,
            &inspect_args(host, batch),
            "inspect running containers",
        ) {
            Ok(stdout) => states.extend(parse_inspect(&stdout)),
            Err(Error::Failed { .. }) => {
                for id in batch {
                    if fallback == 0 {
                        break;
                    }
                    fallback -= 1;
                    stop()?;
                    match listing(
                        program,
                        &inspect_args(host, std::slice::from_ref(id)),
                        "inspect a running container",
                    ) {
                        Ok(stdout) => states.extend(parse_inspect(&stdout)),
                        Err(Error::Failed { details, .. })
                            if details.contains("No such container") =>
                        {
                            gone.insert(id.clone());
                        }
                        Err(Error::Failed { .. }) => {}
                        Err(error) => return Err(error),
                    }
                }
            }
            Err(error) => return Err(error),
        }
    }
    let present: Vec<Listed> = listed
        .into_iter()
        .filter(|listed| !gone.contains(&listed.id))
        .collect();
    let ids = present.iter().map(|listed| listed.id.clone()).collect();
    Ok((complete(&present, &states), ids))
}

/// Units of `listed` whose every member has a state.
pub(crate) fn complete(listed: &[Listed], states: &HashMap<String, State>) -> Vec<Unit> {
    group_by(listed, |listed| &listed.labels)
        .into_iter()
        .filter_map(|members| {
            members
                .into_iter()
                .map(|listed| Some(inspected(listed, states.get(&listed.id)?)))
                .collect::<Option<Vec<_>>>()
                .map(unit)
        })
        .collect()
}

fn inspected(listed: &Listed, state: &State) -> Inspected {
    Inspected {
        auto_remove: state.auto_remove,
        id: listed.id.clone(),
        labels: listed.labels.clone(),
        name: listed.name.clone(),
        network_mode: state.network_mode.clone(),
        open_stdin: state.open_stdin,
        pid: state.pid,
        restart_policy: state.restart_policy.clone(),
        started_at: state.started_at,
    }
}

/// `items` grouped by compose project and folder, in the order each group
/// was first seen; a container without a project is a group of its own.
fn group_by<T>(items: &[T], labels: impl Fn(&T) -> &Labels) -> Vec<Vec<&T>> {
    let mut found: Vec<Vec<&T>> = Vec::new();
    let mut projects: HashMap<(&str, Option<&str>), usize> = HashMap::new();
    for item in items {
        let labels = labels(item);
        if let Some(project) = labels.project.as_deref() {
            let key = (project, labels.working_dir.as_deref());
            if let Some(&index) = projects.get(&key) {
                found[index].push(item);
                continue;
            }
            projects.insert(key, found.len());
        }
        found.push(vec![item]);
    }
    found
}

/// Containers grouped into units, in the order each unit was first seen.
#[cfg(test)]
pub(crate) fn units(containers: &[Inspected]) -> Vec<Unit> {
    group_by(containers, |container| &container.labels)
        .into_iter()
        .map(|members| unit(members.into_iter().cloned().collect()))
        .collect()
}

/// A unit of `containers`, which share their project labels.
fn unit(containers: Vec<Inspected>) -> Unit {
    let labels = containers.first().map(|container| &container.labels);
    Unit {
        project: labels.and_then(|labels| labels.project.clone()),
        working_dir: labels.and_then(|labels| labels.working_dir.clone()),
        containers,
    }
}

/// Never offered for any reason.
pub(crate) fn excluded(container: &Inspected, keep: &[String]) -> bool {
    let kept = |name: &str| keep.iter().any(|kept| kept == name);
    let labels = &container.labels;
    container.auto_remove
        || labels.testcontainers
        || labels.keep
        || labels.swarm
        || kept(&container.name)
        || labels.project.as_deref().is_some_and(kept)
}

/// Kept up on purpose, or maybe attached to: never idle or too long up.
pub(crate) fn wanted_up(container: &Inspected) -> bool {
    container.open_stdin
        || matches!(
            container.restart_policy.as_str(),
            "always" | "unless-stopped"
        )
}

/// Why `unit` is offered; empty when it is not. `idle` says whether one
/// container has been quiet long enough.
pub(crate) fn assess(
    unit: &Unit,
    facts: &Facts<'_>,
    idle: impl Fn(&Inspected) -> bool,
) -> Vec<Why> {
    let containers = &unit.containers;
    if containers.is_empty()
        || containers
            .iter()
            .any(|container| excluded(container, &facts.policy.keep))
    {
        return Vec::new();
    }
    let mut why = Vec::new();
    if let Some(dir) = unit
        .working_dir
        .as_deref()
        .and_then(|dir| normalise(Path::new(dir)))
    {
        if let Some(in_work_tree) = facts.home.and_then(|home| orphaned(&dir, home)) {
            why.push(Why::Orphaned { in_work_tree });
        }
        if facts.tasks.ended(&dir) {
            why.push(Why::TaskEnded);
        }
    }
    if !containers.iter().any(wanted_up) {
        if containers.iter().all(idle) {
            why.push(Why::Idle);
        }
        if long_running(unit, facts.now, facts.policy.max_uptime_days) {
            why.push(Why::LongRunning);
        }
    }
    why
}

/// (c): the youngest container has been up at least `days`. A limit of 0
/// never holds.
pub(crate) fn long_running(unit: &Unit, now: DateTime<Utc>, days: u64) -> bool {
    let Some(youngest) = unit.containers.iter().map(|c| c.started_at).max() else {
        return false;
    };
    days > 0
        && (now - youngest)
            .to_std()
            .is_ok_and(|up| up >= Duration::from_secs(days.saturating_mul(86_400)))
}

/// An absolute path without `.`; `None` for a relative one or one with
/// `..`, which only the file system could resolve.
pub(crate) fn normalise(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => return None,
            other => out.push(other),
        }
    }
    Some(out)
}

/// Places where a missing folder may only be an unmounted disk.
const MEDIA: [&str; 3] = ["/media", "/mnt", "/run/media"];

fn on_media(path: &Path) -> bool {
    MEDIA.iter().any(|media| path.starts_with(media))
}

/// (a): `Some(in_work_tree)` when `dir` is gone from `home`.
pub(crate) fn orphaned(dir: &Path, home: &Path) -> Option<bool> {
    orphaned_with(dir, home, device)
}

#[cfg(unix)]
fn device(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|metadata| metadata.dev())
}

/// No device numbers to compare, so nothing counts as gone.
#[cfg(not(unix))]
fn device(_: &Path) -> Option<u64> {
    None
}

/// [`orphaned`] with `device` giving a path's device. `dir` is walked from
/// `home` one component at a time without following a link: a link, a file,
/// or any error but `ENOENT` means not orphaned. The nearest folder that
/// exists must be on `home`'s device. `home` itself may be a link.
pub(crate) fn orphaned_with(
    dir: &Path,
    home: &Path,
    mut device: impl FnMut(&Path) -> Option<u64>,
) -> Option<bool> {
    let (dir, home) = (normalise(dir)?, normalise(home)?);
    if on_media(&dir) || on_media(&home) || !std::fs::metadata(&home).ok()?.is_dir() {
        return None;
    }
    let mut existing = home.clone();
    let mut gone = false;
    for component in dir.strip_prefix(&home).ok()?.components() {
        let next = existing.join(component);
        match std::fs::symlink_metadata(&next) {
            Ok(metadata) if metadata.file_type().is_dir() => existing = next,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                gone = true;
                break;
            }
            _ => return None,
        }
    }
    if !gone || device(&existing)? != device(&home)? {
        return None;
    }
    Some(in_work_tree(&existing, &home))
}

/// Whether a folder from `existing` up to, but not including, `home` has a
/// `.git` entry. `$HOME/.git` (a dotfiles repository) does not count. An
/// entry that cannot be checked counts, so the row starts unticked.
fn in_work_tree(existing: &Path, home: &Path) -> bool {
    existing
        .ancestors()
        .take_while(|folder| *folder != home)
        .any(
            |folder| match std::fs::symlink_metadata(folder.join(".git")) {
                Ok(_) => true,
                Err(error) => error.kind() != std::io::ErrorKind::NotFound,
            },
        )
}

impl TaskWorktrees {
    /// The worktrees of `tasks` on this machine, split by whether each task
    /// has ended. A terminal worktree that is `home` or one of its ancestors
    /// is ignored, and without `home` none counts.
    pub(crate) fn of(tasks: &[Task], home: Option<&Path>) -> Self {
        let mut found = Self::default();
        for task in tasks.iter().filter(|task| task.host.is_none()) {
            let Some(path) = task
                .worktree
                .as_deref()
                .and_then(|path| normalise(Path::new(path)))
            else {
                continue;
            };
            if !task.state.is_terminal() {
                found.active.push(path);
            } else if home.is_some_and(|home| !home.starts_with(&path)) {
                found.terminal.push(path);
            }
        }
        found
    }

    /// The ledger at `path`, read-only; empty when there is none or it does
    /// not read, so (d) then never holds.
    pub(crate) fn read(path: &Path, home: Option<&Path>) -> Self {
        let tasks = || -> crate::ledger::Result<Vec<Task>> {
            let Some(store) = Store::open_read(path)? else {
                return Ok(Vec::new());
            };
            let mut tasks = Vec::new();
            for root in store.roots(MAX_ROOTS)? {
                tasks.extend(store.tasks_of_root(root.id)?);
            }
            Ok(tasks)
        };
        tasks()
            .map(|tasks| Self::of(&tasks, home))
            .unwrap_or_default()
    }

    /// (d): `dir` is inside an ended task's worktree and no active one's.
    pub(crate) fn ended(&self, dir: &Path) -> bool {
        let inside = |roots: &[PathBuf]| roots.iter().any(|root| dir.starts_with(root));
        inside(&self.terminal) && !inside(&self.active)
    }
}

impl From<&crate::config::Cleanup> for RunningPolicy {
    fn from(config: &crate::config::Cleanup) -> Self {
        Self {
            idle_hours: config.docker_idle_hours,
            keep: config.docker_keep.clone(),
            max_uptime_days: config.docker_max_uptime_days,
        }
    }
}

/// The activity samples' file in OFA's state directory.
const SAMPLES_FILE: &str = "cleanup-docker-activity.json";

/// A unit the scan offers to stop, with what the stop checks again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunningUnit {
    /// `working_dir` as it resolved at the scan, or lexically when it did
    /// not, so the drawer judges "a pane is open in it" without the disk.
    pub(crate) folder: Option<PathBuf>,
    /// The limits and keep list the scan judged it by.
    pub(crate) policy: RunningPolicy,
    /// This scan's sample of each container, by id, for the idle re-check.
    pub(crate) samples: Vec<(String, Sample)>,
    pub(crate) unit: Unit,
    /// How long its youngest container had been up at the scan.
    pub(crate) uptime: Option<Duration>,
    /// Never empty, in the drawer's order.
    pub(crate) why: Vec<Why>,
}

impl RunningUnit {
    /// The compose project's name, or the lone container's.
    pub(crate) fn name(&self) -> &str {
        self.unit
            .project
            .as_deref()
            .or_else(|| self.unit.containers.first().map(|c| c.name.as_str()))
            .unwrap_or_default()
    }
}

/// Where [`classify`] and the stop's re-check read and write; tests give
/// temporary paths. A `None` reads and writes nothing there.
#[derive(Clone, Debug, Default)]
pub(crate) struct Paths {
    /// The cgroup v2 root, `/sys/fs/cgroup`.
    pub(crate) cgroup: PathBuf,
    /// `$HOME`, when it is absolute.
    pub(crate) home: Option<PathBuf>,
    pub(crate) ledger: Option<PathBuf>,
    /// The `/proc` root; a relative one reads no counters.
    pub(crate) proc: PathBuf,
    /// The activity samples' file.
    pub(crate) samples: Option<PathBuf>,
}

impl Paths {
    /// This machine's.
    pub(crate) fn live() -> Self {
        Self {
            cgroup: PathBuf::from("/sys/fs/cgroup"),
            home: std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|home| home.is_absolute()),
            ledger: crate::ledger::path(),
            proc: PathBuf::from("/proc"),
            samples: crate::preferences::state_dir().map(|dir| dir.join(SAMPLES_FILE)),
        }
    }
}

/// Awake time since boot in milliseconds; `None` off Linux.
pub(crate) fn awake_ms() -> Option<u64> {
    activity::awake().and_then(|awake| u64::try_from(awake.as_millis()).ok())
}

/// `container`'s counters, when its network can be measured.
fn read_counters(paths: &Paths, container: &Inspected) -> Option<activity::Counters> {
    if !paths.proc.is_absolute() || !activity::measurable(&container.network_mode) {
        return None;
    }
    activity::counters(&paths.proc, &paths.cgroup, &container.id, container.pid)
}

/// [`classify_with`] at this moment's awake time.
pub(crate) fn classify(
    items: &mut DockerItems,
    policy: &RunningPolicy,
    paths: &Paths,
    now: DateTime<Utc>,
    cancelled: impl Fn() -> bool,
) {
    classify_with(items, policy, paths, now, awake_ms(), cancelled);
}

/// Judges the scan's running units at awake time `awake` (ms), keeps those
/// offered in `items.offered`, and saves the samples unless `cancelled`.
/// A container whose counters cannot be read now loses its old samples, so
/// a quiet stretch from before never counts; one listed but not in a whole
/// unit keeps them. A failed save is logged and never fails the scan: the
/// next one starts from the old file or fresh. Without a listing nothing is
/// judged, and the file is left as it was.
pub(crate) fn classify_with(
    items: &mut DockerItems,
    policy: &RunningPolicy,
    paths: &Paths,
    now: DateTime<Utc>,
    awake: Option<u64>,
    cancelled: impl Fn() -> bool,
) {
    let Some(listed) = &items.listed else {
        return;
    };
    let mut samples = paths
        .samples
        .as_deref()
        .map(activity::load)
        .unwrap_or_default();
    let mut fresh: HashMap<&str, Sample> = HashMap::new();
    for container in items.running.iter().flat_map(|unit| &unit.containers) {
        let sample = awake.zip(read_counters(paths, container));
        match sample {
            Some((awake_ms, counters)) => {
                let sample = Sample {
                    awake_ms,
                    counters,
                    wall: now,
                };
                samples.update(&container.id, container.started_at, sample);
                fresh.insert(container.id.as_str(), sample);
            }
            None => samples.entries.retain(|entry| entry.id != container.id),
        }
    }
    let running: HashSet<&str> = listed.iter().map(String::as_str).collect();
    samples.retain(&running);
    let tasks = paths
        .ledger
        .as_deref()
        .map(|ledger| TaskWorktrees::read(ledger, paths.home.as_deref()))
        .unwrap_or_default();
    let facts = Facts {
        home: paths.home.as_deref(),
        now,
        policy,
        tasks: &tasks,
    };
    let idle = |container: &Inspected| {
        fresh.contains_key(container.id.as_str())
            && samples.idle(&container.id, container.started_at, policy.idle_hours)
    };
    let offered = items
        .running
        .iter()
        .filter_map(|unit| {
            let why = assess(unit, &facts, idle);
            (!why.is_empty()).then(|| offer(unit, why, policy, &fresh, now, facts.home))
        })
        .collect();
    items.offered = offered;
    if cancelled() {
        return;
    }
    if let Some(path) = &paths.samples
        && let Err(error) = activity::save(path, &samples)
    {
        tracing::warn!(%error, "Could not save the Docker activity samples");
    }
}

fn offer(
    unit: &Unit,
    why: Vec<Why>,
    policy: &RunningPolicy,
    fresh: &HashMap<&str, Sample>,
    now: DateTime<Utc>,
    home: Option<&Path>,
) -> RunningUnit {
    // Only a folder under `$HOME` is resolved: one elsewhere may be on a
    // hung network mount, which no cancel could interrupt.
    let folder = unit
        .working_dir
        .as_deref()
        .and_then(|dir| normalise(Path::new(dir)))
        .map(|dir| match home {
            Some(home) if dir.starts_with(home) => std::fs::canonicalize(&dir).unwrap_or(dir),
            _ => dir,
        });
    let samples = unit
        .containers
        .iter()
        .filter_map(|c| Some((c.id.clone(), *fresh.get(c.id.as_str())?)))
        .collect();
    let uptime = unit
        .containers
        .iter()
        .map(|c| c.started_at)
        .max()
        .and_then(|youngest| (now - youngest).to_std().ok());
    RunningUnit {
        folder,
        policy: policy.clone(),
        samples,
        unit: unit.clone(),
        uptime,
        why,
    }
}

/// Whether every reason `offered` was shown with still holds for `fresh`,
/// the unit listed and inspected again just before a stop, by the limits
/// and keep list the scan used. `Idle` reads the counters now.
pub(crate) fn still_offered(
    offered: &RunningUnit,
    fresh: &Unit,
    paths: &Paths,
    now: DateTime<Utc>,
    awake: Option<u64>,
) -> bool {
    let tasks = if offered.why.contains(&Why::TaskEnded) {
        paths
            .ledger
            .as_deref()
            .map(|ledger| TaskWorktrees::read(ledger, paths.home.as_deref()))
            .unwrap_or_default()
    } else {
        TaskWorktrees::default()
    };
    let facts = Facts {
        home: paths.home.as_deref(),
        now,
        policy: &offered.policy,
        tasks: &tasks,
    };
    let wants_idle = offered.why.contains(&Why::Idle);
    let alone = offered.why.iter().all(|why| *why == Why::Idle);
    let idle = |container: &Inspected| {
        wants_idle && quiet_now(offered, container, paths, now, awake, alone).unwrap_or(false)
    };
    let why = assess(fresh, &facts, idle);
    offered.why.iter().all(|reason| why.contains(reason))
}

/// Whether `container` stayed quiet since the scan's sample; `None` when
/// that sample or the counters now are unknown. Within a minute of the
/// scan the rate means nothing: Idle `alone` is then refused, but beside
/// another reason, which still holds on its own, the minute is waived, so
/// a quick confirm is not refused as "in use again". Past the minute, a
/// busy rate refuses either way.
fn quiet_now(
    offered: &RunningUnit,
    container: &Inspected,
    paths: &Paths,
    now: DateTime<Utc>,
    awake: Option<u64>,
    alone: bool,
) -> Option<bool> {
    let (_, then) = offered.samples.iter().find(|(id, _)| *id == container.id)?;
    let sample = Sample {
        awake_ms: awake?,
        counters: read_counters(paths, container)?,
        wall: now,
    };
    if !alone && activity::too_soon(then, &sample) {
        return Some(true);
    }
    Some(activity::still_quiet(then, &sample))
}

#[cfg(test)]
mod tests;
