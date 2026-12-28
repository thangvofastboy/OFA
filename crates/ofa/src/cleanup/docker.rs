//! Docker leftovers on this machine's daemon: dangling images, stopped
//! containers, the builder cache, and volumes no container uses, and the
//! running containers that look unused (`running`), which are only ever
//! stopped. Each is recorded by ID so a later removal acts on exactly what
//! was shown. Only a daemon reached through a local socket is cleanable;
//! any other endpoint is reported and left alone. Every command is pinned
//! to the endpoint that was resolved, with `--host`.

use super::{Error, MAX_OUTPUT, Result};
use chrono::{DateTime, Utc};
use std::{
    collections::HashMap,
    ffi::OsStr,
    path::{Path, PathBuf},
    time::Duration,
};

pub(crate) mod activity;
pub(crate) mod running;

/// How long a listing may take; `system df --verbose` measures volumes.
const TIMEOUT: Duration = Duration::from_secs(60);
/// How long the first contact with the daemon may take.
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// The most items of one kind kept, so a strange daemon cannot grow the
/// report without bound.
const MAX_ITEMS: usize = 10_000;

/// Where the Docker CLI sends its requests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Endpoint {
    /// A socket or named pipe on this machine.
    Local(String),
    /// Anything else: TCP, SSH, or a host that could not be read.
    Remote(String),
}

/// Why Docker could not be asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Unavailable {
    /// No `docker` program on the path.
    NotInstalled,
    /// The program ran but the daemon did not answer; its complaint, as
    /// display text.
    NotResponding(String),
}

/// What the Docker group found.
#[derive(Debug)]
pub(crate) enum Docker {
    /// The daemon on this machine, with what it holds.
    Local {
        host: String,
        items: DockerItems,
    },
    /// A daemon elsewhere, which this machine does not clean.
    Remote {
        host: String,
    },
    Unavailable(Unavailable),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Image {
    pub(crate) id: String,
    pub(crate) size: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Container {
    /// Since it was created; `None` when the daemon's date was not read.
    pub(crate) age: Option<Duration>,
    pub(crate) id: String,
    pub(crate) name: String,
    /// The Compose project it belongs to, if any.
    pub(crate) project: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Volume {
    pub(crate) name: String,
    pub(crate) size: Option<u64>,
}

/// The daemon's leftovers. A listing that failed leaves its list empty and
/// its error in `failed`, so the others are still shown.
#[derive(Debug, Default)]
pub(crate) struct DockerItems {
    /// What `docker builder prune` would free, when it was read.
    pub(crate) build_cache: Option<u64>,
    pub(crate) containers: Vec<Container>,
    pub(crate) failed: Vec<Error>,
    pub(crate) images: Vec<Image>,
    /// The id of every running, paused or restarting container the listing
    /// showed and the inspect did not prove gone; `None` when that listing
    /// failed or was not run, which leaves the activity samples alone.
    pub(crate) listed: Option<Vec<String>>,
    /// The running units offered to stop, with why; see
    /// [`running::classify`].
    pub(crate) offered: Vec<running::RunningUnit>,
    /// Running containers in complete units, listed and inspected; Linux
    /// only, empty elsewhere.
    pub(crate) running: Vec<running::Unit>,
    pub(crate) volumes: Vec<Volume>,
}

/// The endpoint `DOCKER_HOST` names, or else the current context's. Local
/// means the system socket, the rootless socket in `runtime_dir`
/// (`XDG_RUNTIME_DIR`), or a named pipe on this machine. Any other Unix
/// socket may be forwarded from another machine, so it is remote. That
/// includes Docker Desktop's, under `~/.docker`: nothing about the path
/// shows that the daemon behind it is this machine's, so it is refused
/// rather than trusted by name.
pub(super) fn endpoint(
    docker_host: Option<&str>,
    context_host: &str,
    runtime_dir: Option<&Path>,
) -> Endpoint {
    let host = docker_host
        .map(str::trim)
        .filter(|host| !host.is_empty())
        .unwrap_or_else(|| context_host.trim());
    let local = host
        .strip_prefix("unix://")
        .is_some_and(|path| local_socket(Path::new(path), runtime_dir))
        || host.starts_with("npipe:////./pipe/");
    if local {
        Endpoint::Local(host.to_owned())
    } else {
        Endpoint::Remote(host.to_owned())
    }
}

/// Whether `socket` is one of the local daemon sockets, compared by the
/// directories they resolve to, so `/var/run` and `/run` are one place.
fn local_socket(socket: &Path, runtime_dir: Option<&Path>) -> bool {
    if !socket.is_absolute() {
        return false;
    }
    let Some(resolved) = resolve_socket(socket) else {
        return false;
    };
    let system = Path::new("/var/run/docker.sock");
    let rootless = runtime_dir
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("docker.sock"));
    std::iter::once(system)
        .chain(rootless.as_deref())
        .filter_map(resolve_socket)
        .any(|allowed| allowed == resolved)
}

/// `socket` with its directory resolved; the socket itself need not exist.
fn resolve_socket(socket: &Path) -> Option<PathBuf> {
    let name = socket.file_name()?;
    let parent = std::fs::canonicalize(socket.parent()?).ok()?;
    Some(parent.join(name))
}

pub(super) fn context_args() -> Vec<String> {
    strings(&[
        "context",
        "inspect",
        "--format",
        "{{.Endpoints.docker.Host}}",
    ])
}

pub(super) fn version_args(host: &str) -> Vec<String> {
    pinned(host, &["version", "--format", "{{.Server.Version}}"])
}

pub(super) fn images_args(host: &str) -> Vec<String> {
    pinned(
        host,
        &[
            "image",
            "ls",
            "--quiet",
            "--no-trunc",
            "--filter",
            "dangling=true",
        ],
    )
}

pub(super) fn image_sizes_args(host: &str, ids: &[Image]) -> Vec<String> {
    let mut args = pinned(
        host,
        &["image", "inspect", "--format", "{{.Id}}\t{{.Size}}"],
    );
    args.extend(ids.iter().map(|image| image.id.clone()));
    args
}

/// How many tags image `id` has; a dangling image has none.
pub(super) fn image_tags_args(host: &str, id: &str) -> Vec<String> {
    pinned(
        host,
        &["image", "inspect", "--format", "{{len .RepoTags}}", id],
    )
}

pub(super) fn containers_args(host: &str) -> Vec<String> {
    pinned(
        host,
        &[
            "container",
            "ls",
            "--all",
            "--no-trunc",
            "--filter",
            "status=created",
            "--filter",
            "status=dead",
            "--filter",
            "status=exited",
            "--format",
            "{{.ID}}\t{{.Names}}\t{{.Label \"com.docker.compose.project\"}}\t{{.CreatedAt}}",
        ],
    )
}

pub(super) fn volumes_args(host: &str) -> Vec<String> {
    pinned(
        host,
        &["volume", "ls", "--quiet", "--filter", "dangling=true"],
    )
}

pub(super) fn df_args(host: &str) -> Vec<String> {
    pinned(host, &["system", "df", "--format", "{{json .}}"])
}

pub(super) fn df_verbose_args(host: &str) -> Vec<String> {
    pinned(
        host,
        &["system", "df", "--verbose", "--format", "{{json .}}"],
    )
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

fn pinned(host: &str, args: &[&str]) -> Vec<String> {
    let mut all = vec!["--host".to_owned(), host.to_owned()];
    all.extend(strings(args));
    all
}

/// A size as Docker prints it, such as `1.2GB`, `512kB`, or `0B`, in
/// decimal units. Text after the first space, such as `(50%)`, is ignored.
pub(super) fn parse_size(text: &str) -> Option<u64> {
    let text = text.split_whitespace().next()?;
    let split = text.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = text.split_at(split);
    let number: f64 = number.parse().ok()?;
    let scale = match unit {
        "B" => 1e0,
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "PB" => 1e15,
        _ => return None,
    };
    let bytes = number * scale;
    // Saturates; a negative or NaN size is not a size.
    (bytes.is_finite() && bytes >= 0.0).then(|| bytes.round() as u64)
}

/// An ID or name safe to hand back to Docker: bounded, printable, and not
/// an option.
pub(super) fn valid_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 256
        && !text.starts_with('-')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '.' | '-'))
}

/// One ID or name per line, valid ones only, without repeats.
pub(super) fn parse_names(stdout: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    stdout
        .lines()
        .map(str::trim)
        .filter(|name| valid_name(name) && seen.insert(*name))
        .take(MAX_ITEMS)
        .map(str::to_owned)
        .collect()
}

/// `ID<TAB>bytes` lines from `image inspect`.
pub(super) fn parse_image_sizes(stdout: &str) -> HashMap<String, u64> {
    stdout
        .lines()
        .filter_map(|line| {
            let (id, size) = line.trim().split_once('\t')?;
            Some((id.to_owned(), size.trim().parse().ok()?))
        })
        .collect()
}

/// `container ls` lines in [`containers_args`]'s format. A line whose ID is
/// not valid is dropped; a date that cannot be read leaves the age unknown.
pub(super) fn parse_containers(stdout: &str, now: DateTime<Utc>) -> Vec<Container> {
    stdout
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let id = fields.next()?.trim();
            if !valid_name(id) {
                return None;
            }
            let name = crate::pull_request::clean(fields.next().unwrap_or_default().trim());
            let project = fields
                .next()
                .map(str::trim)
                .filter(|project| !project.is_empty())
                .map(crate::pull_request::clean);
            let age = fields
                .next()
                .and_then(parse_created)
                .and_then(|created| (now - created).to_std().ok());
            Some(Container {
                age,
                id: id.to_owned(),
                name,
                project,
            })
        })
        .take(MAX_ITEMS)
        .collect()
}

/// Docker's `CreatedAt`, such as `2026-01-15 10:23:45 +0700 +07`; the zone
/// name at the end is not needed.
fn parse_created(text: &str) -> Option<DateTime<Utc>> {
    let fields: Vec<&str> = text.split_whitespace().take(3).collect();
    let text = fields.join(" ");
    DateTime::parse_from_str(&text, "%Y-%m-%d %H:%M:%S %z")
        .ok()
        .map(|time| time.with_timezone(&Utc))
}

/// Volume sizes by name from `system df --verbose --format '{{json .}}'`.
pub(super) fn parse_volume_sizes(stdout: &str) -> HashMap<String, Option<u64>> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(stdout.trim()) else {
        return HashMap::new();
    };
    value
        .get("Volumes")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|volume| {
            let name = volume.get("Name")?.as_str()?;
            let size = volume
                .get("Size")
                .and_then(serde_json::Value::as_str)
                .and_then(parse_size);
            Some((name.to_owned(), size))
        })
        .collect()
}

/// What the builder cache could free, from the `Build Cache` row of
/// `system df --format '{{json .}}'`.
pub(super) fn parse_build_cache(stdout: &str) -> Option<u64> {
    stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line.trim()).ok())
        .find(|row| row.get("Type").and_then(serde_json::Value::as_str) == Some("Build Cache"))
        .and_then(|row| {
            row.get("Reclaimable")
                .and_then(serde_json::Value::as_str)
                .and_then(parse_size)
        })
}

/// What the builder cache could free, from the `BuildCache` records of
/// `system df --verbose --format '{{json .}}'`: the records neither in use
/// nor shared, which is how the Docker CLI sums its `Reclaimable`. `None`
/// when the output has no such records list or a size does not read, so
/// the plain `system df` is asked instead.
pub(super) fn parse_verbose_build_cache(stdout: &str) -> Option<u64> {
    let value = serde_json::from_str::<serde_json::Value>(stdout.trim()).ok()?;
    let flag = |record: &serde_json::Value, key: &str| match record.get(key) {
        Some(serde_json::Value::Bool(set)) => *set,
        Some(serde_json::Value::String(text)) => text == "true",
        _ => false,
    };
    value
        .get("BuildCache")?
        .as_array()?
        .iter()
        .filter(|record| !flag(record, "InUse") && !flag(record, "Shared"))
        .try_fold(0_u64, |total, record| {
            let size = record.get("Size")?.as_str().and_then(parse_size)?;
            Some(total.saturating_add(size))
        })
}

/// How a `docker` run went, before its output is read.
enum Run {
    Ran(crate::process::Output),
    Missing,
}

fn docker(
    program: &OsStr,
    args: &[String],
    timeout: Duration,
    operation: &'static str,
) -> Result<Run> {
    match crate::process::run_bounded(program, args, [("LC_ALL", "C")], "", timeout, MAX_OUTPUT) {
        Ok(output) => Ok(Run::Ran(output)),
        Err(crate::process::Error::Spawn(error))
            if error.kind() == std::io::ErrorKind::NotFound =>
        {
            Ok(Run::Missing)
        }
        Err(source) => Err(Error::Run {
            program: "docker",
            operation,
            source,
        }),
    }
}

/// A listing's standard output, or why it failed.
pub(super) fn listing(program: &OsStr, args: &[String], operation: &'static str) -> Result<String> {
    let output = match docker(program, args, TIMEOUT, operation)? {
        Run::Ran(output) => output,
        Run::Missing => {
            return Err(Error::Failed {
                program: "docker",
                operation,
                details: String::new(),
            });
        }
    };
    if !output.status.success() {
        return Err(Error::Failed {
            program: "docker",
            operation,
            details: crate::process::complaint(&output.stderr),
        });
    }
    if output.truncated {
        return Err(Error::Output {
            program: "docker",
            operation,
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The endpoint, from `DOCKER_HOST` or the current context.
pub(super) fn resolve(
    program: &OsStr,
    environment: Environment<'_>,
) -> std::result::Result<Endpoint, Unavailable> {
    let runtime_dir = environment.runtime_dir;
    if let Some(host) = environment
        .docker_host
        .filter(|host| !host.trim().is_empty())
    {
        return Ok(endpoint(Some(host), "", runtime_dir));
    }
    match docker(
        program,
        &context_args(),
        PROBE_TIMEOUT,
        "read the current context",
    ) {
        Ok(Run::Missing) => Err(Unavailable::NotInstalled),
        Ok(Run::Ran(output)) if output.status.success() => Ok(endpoint(
            None,
            &String::from_utf8_lossy(&output.stdout),
            runtime_dir,
        )),
        Ok(Run::Ran(output)) => Err(Unavailable::NotResponding(crate::process::complaint(
            &output.stderr,
        ))),
        Err(_) => Err(Unavailable::NotResponding(String::new())),
    }
}

/// Whether the daemon at `host` answers.
fn probe(program: &OsStr, host: &str) -> std::result::Result<(), Unavailable> {
    match docker(
        program,
        &version_args(host),
        PROBE_TIMEOUT,
        "reach the daemon",
    ) {
        Ok(Run::Ran(output)) if output.status.success() => Ok(()),
        Ok(Run::Ran(output)) => Err(Unavailable::NotResponding(crate::process::complaint(
            &output.stderr,
        ))),
        Ok(Run::Missing) => Err(Unavailable::NotInstalled),
        Err(_) => Err(Unavailable::NotResponding(String::new())),
    }
}

/// What the Docker daemon on this machine holds. Blocking: run off the UI
/// thread. Docker being absent is a state, not an error; only cancellation
/// is.
pub(super) fn scan(now: DateTime<Utc>, cancelled: &impl Fn() -> bool) -> Result<Docker> {
    let docker_host = std::env::var("DOCKER_HOST").ok();
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let environment = Environment {
        docker_host: docker_host.as_deref(),
        runtime_dir: runtime_dir.as_deref(),
    };
    scan_with(OsStr::new("docker"), environment, now, cancelled)
}

/// The running units of this machine's Docker daemon, with the host they
/// were listed at; `None` when Docker is absent, remote or does not
/// answer. Blocking: run off the UI thread.
#[cfg(target_os = "linux")]
pub(crate) fn local_units() -> Option<(String, Vec<running::Unit>)> {
    let docker_host = std::env::var("DOCKER_HOST").ok();
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let environment = Environment {
        docker_host: docker_host.as_deref(),
        runtime_dir: runtime_dir.as_deref(),
    };
    let program = OsStr::new("docker");
    let Ok(Endpoint::Local(host)) = resolve(program, environment) else {
        return None;
    };
    match running::list(program, &host, &|| Ok(())) {
        Ok((units, _)) => Some((host, units)),
        Err(error) => {
            tracing::warn!(%error, "Docker was left out of junk clean up");
            None
        }
    }
}

/// The variables that choose the daemon, read once at the boundary.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Environment<'a> {
    /// `DOCKER_HOST`.
    pub(super) docker_host: Option<&'a str>,
    /// `XDG_RUNTIME_DIR`, where a rootless daemon's socket is.
    pub(super) runtime_dir: Option<&'a Path>,
}

/// [`scan`] with `program` as the Docker CLI.
pub(super) fn scan_with(
    program: &OsStr,
    environment: Environment<'_>,
    now: DateTime<Utc>,
    cancelled: &impl Fn() -> bool,
) -> Result<Docker> {
    let host = match resolve(program, environment) {
        Ok(Endpoint::Local(host)) => host,
        Ok(Endpoint::Remote(host)) => return Ok(Docker::Remote { host }),
        Err(unavailable) => return Ok(Docker::Unavailable(unavailable)),
    };
    if let Err(unavailable) = probe(program, &host) {
        return Ok(Docker::Unavailable(unavailable));
    }
    let mut items = DockerItems::default();
    let stop = || {
        if cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    };
    stop()?;
    match listing(program, &images_args(&host), "list dangling images") {
        Ok(stdout) => {
            items.images = parse_names(&stdout)
                .into_iter()
                .map(|id| Image { id, size: None })
                .collect();
            if !items.images.is_empty() {
                match listing(
                    program,
                    &image_sizes_args(&host, &items.images),
                    "read image sizes",
                ) {
                    Ok(stdout) => {
                        let sizes = parse_image_sizes(&stdout);
                        for image in &mut items.images {
                            image.size = sizes.get(&image.id).copied();
                        }
                    }
                    Err(error) => items.failed.push(error),
                }
            }
        }
        Err(error) => items.failed.push(error),
    }
    stop()?;
    match listing(program, &containers_args(&host), "list stopped containers") {
        Ok(stdout) => items.containers = parse_containers(&stdout, now),
        Err(error) => items.failed.push(error),
    }
    // Only Linux: the activity samples need `/proc`, and elsewhere the
    // daemon runs in a VM.
    #[cfg(target_os = "linux")]
    {
        stop()?;
        match running::list(program, &host, &stop) {
            Ok((running, listed)) => {
                items.running = running;
                items.listed = Some(listed);
            }
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(error) => items.failed.push(error),
        }
    }
    stop()?;
    match listing(program, &volumes_args(&host), "list unused volumes") {
        Ok(stdout) => {
            items.volumes = parse_names(&stdout)
                .into_iter()
                .map(|name| Volume { name, size: None })
                .collect();
        }
        Err(error) => items.failed.push(error),
    }
    // Each `system df` has the daemon measure everything, so the verbose one
    // that sizes volumes also gives the builder cache when it can.
    let mut build_cache = None;
    if !items.volumes.is_empty() {
        stop()?;
        match listing(program, &df_verbose_args(&host), "read volume sizes") {
            Ok(stdout) => {
                let sizes = parse_volume_sizes(&stdout);
                for volume in &mut items.volumes {
                    volume.size = sizes.get(&volume.name).copied().flatten();
                }
                build_cache = parse_verbose_build_cache(&stdout);
            }
            Err(error) => items.failed.push(error),
        }
    }
    if build_cache.is_none() {
        stop()?;
        match listing(program, &df_args(&host), "read the builder cache") {
            Ok(stdout) => build_cache = parse_build_cache(&stdout),
            Err(error) => items.failed.push(error),
        }
    }
    items.build_cache = build_cache;
    Ok(Docker::Local { host, items })
}
