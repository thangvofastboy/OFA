//! The groups only the administrator can clean: the apt cache, unused
//! packages and old kernels, old snap revisions, and the system journal.
//! The scan only previews them, unprivileged and read-only: every program
//! it runs gets its arguments from a pure function here, so a test can prove
//! none of them writes. Each group is available only when the programs its
//! preview and its removal run exist at their absolute paths, `pkexec`
//! included, and only on Linux.

pub(super) mod sweep;

use super::{CacheSize, EntryLine, ItemKind, MAX_OUTPUT, Phase, Result, Size, Step};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

/// The programs the groups run, by absolute path. Only these are ever run.
pub(super) const APT_GET: &str = "/usr/bin/apt-get";
pub(super) const APT_MARK: &str = "/usr/bin/apt-mark";
pub(super) const DPKG: &str = "/usr/bin/dpkg";
pub(super) const FIND: &str = "/usr/bin/find";
pub(super) const JOURNALCTL: &str = "/usr/bin/journalctl";
pub(super) const PKEXEC: &str = "/usr/bin/pkexec";
pub(super) const SNAP: &str = "/usr/bin/snap";
pub(super) const UNAME: &str = "/usr/bin/uname";

/// Where apt keeps the packages it downloaded.
pub(super) const APT_ARCHIVES: &str = "/var/cache/apt/archives";
/// Where snapd keeps each revision's file, `NAME_REV.snap`.
pub(super) const SNAP_FILES: &str = "/var/lib/snapd/snaps";
/// Where journald writes, persistent and volatile.
pub(super) const JOURNAL_DIRS: [&str; 2] = ["/var/log/journal", "/run/log/journal"];

/// The most packages, and the most snap revisions, offered; the rest are
/// counted as more not shown.
pub(super) const MAX_OFFERED: usize = 256;
/// The journal size `journalctl --vacuum-size` keeps, in bytes (`200M`).
pub(super) const JOURNAL_KEEP: u64 = 200 * 1024 * 1024;
/// The most directory entries read for one size or readability check.
const MAX_FILES: usize = 65_536;
/// How long one preview program may take.
const TIMEOUT: Duration = Duration::from_secs(30);
/// The only `PATH` a program the groups run sees.
pub(super) const PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("{program} could not {operation}: {details}")]
    Failed {
        program: &'static str,
        operation: &'static str,
        details: String,
    },
    #[error("{program} printed output that was not understood while trying to {operation}")]
    Output {
        program: &'static str,
        operation: &'static str,
    },
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{program} could not {operation}")]
    Run {
        program: &'static str,
        operation: &'static str,
        #[source]
        source: crate::process::Error,
    },
    // keep-sorted end
}

/// The system groups, in the order their commands run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Part {
    AptCache,
    Packages,
    Snaps,
    Journal,
    RotatedLogs,
    CrashReports,
    Coredumps,
    SnapdCache,
}

impl Part {
    pub(crate) const ALL: &[Self] = &[
        Self::AptCache,
        Self::Packages,
        Self::Snaps,
        Self::Journal,
        Self::RotatedLogs,
        Self::CrashReports,
        Self::Coredumps,
        Self::SnapdCache,
    ];

    /// The programs its preview and its removal need.
    fn programs(self) -> &'static [&'static str] {
        match self {
            Self::AptCache => &[PKEXEC, APT_GET],
            Self::Packages => &[PKEXEC, APT_GET, APT_MARK, DPKG],
            Self::Snaps => &[PKEXEC, SNAP],
            Self::Journal => &[PKEXEC, JOURNALCTL],
            Self::RotatedLogs | Self::CrashReports | Self::Coredumps | Self::SnapdCache => {
                &[PKEXEC, FIND]
            }
        }
    }
}

/// Why a system group cannot be offered on this machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Absent {
    /// Only Linux has these groups.
    NotLinux,
    /// The first program it needs that is not at its absolute path.
    Program(&'static str),
}

/// A package autoremove would remove, by its validated name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Package {
    /// One of a kernel's packages, never the running kernel's.
    pub(crate) kernel: bool,
    pub(crate) name: String,
}

/// A disabled snap revision, by its validated name and revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Snap {
    pub(crate) name: String,
    pub(crate) revision: String,
    /// Its file's size, when it could be read.
    pub(crate) size: Option<u64>,
}

/// One thing a system group offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    // keep-sorted start
    /// The `.deb` files `apt-get clean` deletes.
    AptCache(CacheSize),
    /// Up to this much is freed by vacuuming the journal to
    /// [`JOURNAL_KEEP`]: only archived files go, the active ones stay.
    Journal(u64),
    Package(Package),
    Snap(Snap),
    /// What one of the sweeps deletes, as one item: `files` files of
    /// `size` in all, unknown where only root can read the folder.
    Sweep {
        files: usize,
        part: Part,
        size: Option<CacheSize>,
    },
    // keep-sorted end
}

impl Entry {
    pub(crate) fn kind(&self) -> ItemKind {
        match self {
            Self::AptCache(_) => ItemKind::AptCache,
            Self::Journal(_) => ItemKind::Journal,
            Self::Package(_) => ItemKind::AptPackage,
            Self::Snap(_) => ItemKind::SnapRevision,
            Self::Sweep { part, .. } => match part {
                Part::AptCache => ItemKind::AptCache,
                Part::Packages => ItemKind::AptPackage,
                Part::Snaps => ItemKind::SnapRevision,
                Part::Journal => ItemKind::Journal,
                Part::RotatedLogs => ItemKind::RotatedLogs,
                Part::CrashReports => ItemKind::CrashReport,
                Part::Coredumps => ItemKind::Coredump,
                Part::SnapdCache => ItemKind::SnapdCache,
            },
        }
    }

    /// The name that says which; empty for the groups of one item.
    pub(crate) fn name(&self) -> String {
        match self {
            Self::AptCache(_) | Self::Journal(_) | Self::Sweep { .. } => String::new(),
            Self::Package(package) => package.name.clone(),
            Self::Snap(snap) => format!("{} {}", snap.name, snap.revision),
        }
    }

    /// What removing it frees; `exact` is false for a bound.
    pub(crate) fn size(&self) -> Option<Size> {
        match self {
            Self::AptCache(size) => Some((*size).into()),
            Self::Journal(bytes) => Some(Size {
                bytes: *bytes,
                exact: false,
            }),
            Self::Package(_) => None,
            Self::Snap(snap) => snap.size.map(|bytes| Size { bytes, exact: true }),
            Self::Sweep { size, .. } => size.map(Into::into),
        }
    }

    pub(crate) fn line(&self) -> EntryLine {
        EntryLine {
            kind: self.kind(),
            name: self.name(),
            size: self.size(),
        }
    }
}

/// What the system groups found.
#[derive(Debug, Default)]
pub(crate) struct System {
    /// Previews that failed; their group offers nothing.
    pub(crate) failed: Vec<(Part, Error)>,
    pub(crate) found: Vec<Entry>,
    /// Packages past [`MAX_OFFERED`], not shown.
    pub(crate) more_packages: usize,
    /// Snap revisions past [`MAX_OFFERED`], not shown.
    pub(crate) more_snaps: usize,
    /// The groups that cannot be offered here, and why; every other one
    /// was previewed.
    pub(crate) unavailable: Vec<(Part, Absent)>,
}

impl System {
    /// How many items were left out past the caps.
    pub(crate) fn more(&self) -> usize {
        self.more_packages.saturating_add(self.more_snaps)
    }
}

/// `apt-get` simulating autoremove: `--simulate` never changes anything
/// and takes no lock.
pub(super) fn apt_simulate_args() -> [&'static str; 2] {
    ["--simulate", "autoremove"]
}

/// `apt-mark` listing the packages installed by hand.
pub(super) fn apt_manual_args() -> [&'static str; 1] {
    ["showmanual"]
}

/// `snap` listing every revision, disabled ones included.
pub(super) fn snap_list_args() -> [&'static str; 2] {
    ["list", "--all"]
}

/// `journalctl` reporting what its files take up.
pub(super) fn journal_usage_args() -> [&'static str; 1] {
    ["--disk-usage"]
}

/// `uname` printing the running kernel's release.
pub(super) fn kernel_release_args() -> [&'static str; 1] {
    ["-r"]
}

/// A Debian package name, multiarch qualifier included:
/// `^[a-z0-9][a-z0-9+.-]{0,127}(:[a-z0-9-]{1,32})?$`.
pub(super) fn valid_package(text: &str) -> bool {
    let (name, arch) = match text.split_once(':') {
        Some((name, arch)) => (name, Some(arch)),
        None => (text, None),
    };
    let mut chars = name.chars();
    let first = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    first
        && name.len() <= 128
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '+' | '.' | '-'))
        && arch.is_none_or(|arch| {
            (1..=32).contains(&arch.len())
                && arch
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

/// A snap name, with an optional `_KEY` instance key: lowercase letters,
/// digits and inner hyphens, at most 40, then at most 10 for the key.
pub(super) fn valid_snap(text: &str) -> bool {
    let (name, key) = match text.split_once('_') {
        Some((name, key)) => (name, Some(key)),
        None => (text, None),
    };
    let word = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    (1..=40).contains(&name.len())
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.chars().all(|c| word(c) || c == '-')
        && name.chars().any(|c| c.is_ascii_lowercase())
        && key.is_none_or(|key| (1..=10).contains(&key.len()) && key.chars().all(word))
}

/// A snap revision: digits, or `x` and digits for one installed locally.
pub(super) fn valid_revision(text: &str) -> bool {
    let digits = text.strip_prefix('x').unwrap_or(text);
    (1..=20).contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_digit())
}

/// A kernel release as `uname -r` prints it, such as `6.8.0-45-generic`.
pub(super) fn parse_release(stdout: &str) -> Option<String> {
    let release = stdout.trim();
    let valid = (1..=64).contains(&release.len())
        && release.starts_with(|c: char| c.is_ascii_digit())
        && release
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_' | '~'));
    valid.then(|| release.to_owned())
}

/// The names in `Remv NAME [VERSION]` lines of a simulation, valid ones
/// only, without repeats, in order.
pub(super) fn parse_autoremove(stdout: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    stdout
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            (words.next() == Some("Remv")).then(|| words.next())?
        })
        .filter(|name| valid_package(name) && seen.insert(*name))
        .map(str::to_owned)
        .collect()
}

/// One valid package name per line, as `apt-mark showmanual` prints them.
pub(super) fn parse_manual(stdout: &str) -> HashSet<String> {
    stdout
        .lines()
        .map(str::trim)
        .filter(|name| valid_package(name))
        .map(str::to_owned)
        .collect()
}

/// The `(name, revision)` of every disabled row of `snap list --all`,
/// valid ones only, without repeats. A row's notes are its last column.
pub(super) fn parse_disabled_snaps(stdout: &str) -> Vec<(String, String)> {
    let mut seen = HashSet::new();
    stdout
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let [name, _version, revision, .., notes] = fields.as_slice() else {
                return None;
            };
            let disabled = fields.len() >= 6 && notes.split(',').any(|note| note == "disabled");
            (disabled && valid_snap(name) && valid_revision(revision))
                .then(|| ((*name).to_owned(), (*revision).to_owned()))
        })
        .filter(|pair| seen.insert(pair.clone()))
        .collect()
}

/// The bytes in `... take up 1.2G in the file system.`, which journalctl
/// prints in binary units with one decimal.
pub(super) fn parse_journal_usage(stdout: &str) -> Option<u64> {
    let (_, rest) = stdout.split_once("take up ")?;
    let size = rest.split_whitespace().next()?;
    let split = size.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = size.split_at(split);
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let number: f64 = number.parse().ok()?;
    let power = match unit {
        "B" => 0,
        "K" => 1,
        "M" => 2,
        "G" => 3,
        "T" => 4,
        "P" => 5,
        "E" => 6,
        _ => return None,
    };
    let bytes = number * 1024f64.powi(power);
    // Saturates; a size too large for u64 is not a size.
    (bytes.is_finite() && bytes < u64::MAX as f64).then(|| bytes.round() as u64)
}

/// What vacuuming to [`JOURNAL_KEEP`] frees from `usage`.
pub(super) fn journal_reclaimable(usage: u64) -> u64 {
    usage.saturating_sub(JOURNAL_KEEP)
}

/// The journal's entry for `usage` bytes on disk, when vacuuming frees any.
pub(super) fn journal_entry(usage: u64) -> Option<Entry> {
    Some(journal_reclaimable(usage))
        .filter(|bytes| *bytes > 0)
        .map(Entry::Journal)
}

/// Whether `name` is one of a kernel's versioned packages, such as
/// `linux-image-6.8.0-45-generic` or `linux-hwe-6.8-headers-6.8.0-45`.
pub(super) fn is_kernel(name: &str) -> bool {
    let name = name.split(':').next().unwrap_or(name);
    name.starts_with("linux-")
        && name
            .split('-')
            .any(|part| part.starts_with(|c: char| c.is_ascii_digit()) && part.contains('.'))
}

/// Whether `name` belongs to the kernel `release` is: it names the
/// release's version, its leading parts that start with a digit
/// (`6.8.0-1012` of `6.8.0-1012-nvidia-64k`), as whole parts. So every
/// flavour's headers match, `linux-headers-6.8.0-1012` included, and
/// `linux-image-6.8.0-10120-nvidia` does not.
pub(super) fn of_release(name: &str, release: &str) -> bool {
    let parts = release
        .split('-')
        .take_while(|part| part.starts_with(|c: char| c.is_ascii_digit()))
        .count();
    let base = release
        .split('-')
        .take(parts.max(1))
        .collect::<Vec<_>>()
        .join("-");
    let needle = format!("-{base}");
    name.match_indices(&needle).any(|(at, _)| {
        name[at + needle.len()..]
            .chars()
            .next()
            .is_none_or(|next| matches!(next, '-' | ':'))
    })
}

/// The packages to offer from autoremove's `names`: never one installed by
/// hand, never the running kernel's, and no kernel package at all when the
/// running kernel is unknown. At most [`MAX_OFFERED`], and how many more.
pub(super) fn offered_packages(
    names: Vec<String>,
    manual: &HashSet<String>,
    release: Option<&str>,
) -> (Vec<Package>, usize) {
    let packages: Vec<Package> = names
        .into_iter()
        .filter(|name| !manual.contains(name))
        .filter(|name| match release {
            Some(release) => !of_release(name, release),
            None => !is_kernel(name),
        })
        .map(|name| Package {
            kernel: is_kernel(&name),
            name,
        })
        .collect();
    capped(packages)
}

/// The first [`MAX_OFFERED`] of `items`, and how many more there were.
pub(super) fn capped<T>(mut items: Vec<T>) -> (Vec<T>, usize) {
    let more = items.len().saturating_sub(MAX_OFFERED);
    items.truncate(MAX_OFFERED);
    (items, more)
}

/// Scan the system groups. Blocking: run off the UI thread. Only Linux has
/// them; elsewhere every group is unavailable and nothing runs.
pub(super) fn scan(
    progress: &mut impl FnMut(Step),
    cancelled: &impl Fn() -> bool,
) -> Result<System> {
    #[cfg(target_os = "linux")]
    let root = Some(Path::new("/"));
    #[cfg(not(target_os = "linux"))]
    let root = None;
    scan_with(root, progress, cancelled)
}

/// [`scan`] of the machine at `root`, where each absolute path is looked
/// up; `None` is a machine that is not Linux.
pub(super) fn scan_with(
    root: Option<&Path>,
    progress: &mut impl FnMut(Step),
    cancelled: &impl Fn() -> bool,
) -> Result<System> {
    let mut system = System::default();
    let Some(root) = root else {
        system.unavailable = Part::ALL
            .iter()
            .map(|part| (*part, Absent::NotLinux))
            .collect();
        return Ok(system);
    };
    for (done, part) in Part::ALL.iter().copied().enumerate() {
        if cancelled() {
            return Err(super::Error::Cancelled);
        }
        if let Some(missing) = part
            .programs()
            .iter()
            .find(|program| !executable(&under(root, program)))
        {
            system.unavailable.push((part, Absent::Program(missing)));
            continue;
        }
        progress(Step {
            done,
            phase: Phase::System,
            total: Part::ALL.len(),
        });
        match preview(root, part, &mut system, cancelled) {
            Ok(()) => {}
            Err(Halt::Cancelled) => return Err(super::Error::Cancelled),
            Err(Halt::Failed(error)) => system.failed.push((part, error)),
        }
    }
    Ok(system)
}

/// Why a preview stopped early.
enum Halt {
    Cancelled,
    Failed(Error),
}

impl From<Error> for Halt {
    fn from(error: Error) -> Self {
        Self::Failed(error)
    }
}

/// One group's preview, added to `system`. Cancelling stops it before its
/// next program.
fn preview(
    root: &Path,
    part: Part,
    system: &mut System,
    cancelled: &impl Fn() -> bool,
) -> Result<(), Halt> {
    let ask = |program, args: &[&str], operation| {
        if cancelled() {
            return Err(Halt::Cancelled);
        }
        Ok(run(root, program, args, operation)?)
    };
    match part {
        Part::AptCache => {
            let size = deb_size(&under(root, APT_ARCHIVES))?;
            if size.bytes() > 0 {
                system.found.push(Entry::AptCache(size));
            }
        }
        Part::Packages => {
            let simulated = ask(APT_GET, &apt_simulate_args(), "simulate autoremove")?;
            let manual = ask(APT_MARK, &apt_manual_args(), "list manual packages")?;
            // A release that cannot be read offers no kernel at all.
            let release = match ask(UNAME, &kernel_release_args(), "read the kernel release") {
                Ok(stdout) => parse_release(&stdout),
                Err(Halt::Cancelled) => return Err(Halt::Cancelled),
                Err(Halt::Failed(_)) => None,
            };
            let (packages, more) = offered_packages(
                parse_autoremove(&simulated),
                &parse_manual(&manual),
                release.as_deref(),
            );
            system
                .found
                .extend(packages.into_iter().map(Entry::Package));
            system.more_packages = more;
        }
        Part::Snaps => {
            let listed = ask(SNAP, &snap_list_args(), "list snap revisions")?;
            let (pairs, more) = capped(parse_disabled_snaps(&listed));
            let files = under(root, SNAP_FILES);
            system
                .found
                .extend(pairs.into_iter().map(|(name, revision)| {
                    let size = fs::symlink_metadata(files.join(format!("{name}_{revision}.snap")))
                        .ok()
                        .filter(fs::Metadata::is_file)
                        .map(|metadata| metadata.len());
                    Entry::Snap(Snap {
                        name,
                        revision,
                        size,
                    })
                }));
            system.more_snaps = more;
        }
        Part::Journal => {
            // The files' blocks count every journal, the ones this user
            // cannot read too; journalctl counts only those it can open.
            let usage = match journal_blocks(&JOURNAL_DIRS.map(|dir| under(root, dir))) {
                Some(usage) => usage,
                None => {
                    let stdout = ask(JOURNALCTL, &journal_usage_args(), "measure the journal")?;
                    parse_journal_usage(&stdout).ok_or(Error::Output {
                        program: "journalctl",
                        operation: "measure the journal",
                    })?
                }
            };
            system.found.extend(journal_entry(usage));
        }
        // Only a directory root owns is swept, as the helper checks too.
        Part::RotatedLogs | Part::CrashReports | Part::Coredumps | Part::SnapdCache => {
            system
                .found
                .extend(sweep::preview(root, part, 0, SystemTime::now()));
        }
    }
    Ok(())
}

/// The absolute `path` on the machine at `root`.
pub(super) fn under(root: &Path, path: &str) -> PathBuf {
    root.join(path.trim_start_matches('/'))
}

/// Whether `path` is a file that can be run.
fn executable(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    let runnable = std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let runnable = true;
    metadata.is_file() && runnable
}

/// Runs `program` read-only at `root`, bounded, in `/` with a clean
/// environment, untranslated messages and nothing on its input, and returns
/// what it printed.
pub(super) fn run(
    root: &Path,
    program: &'static str,
    args: &[&str],
    operation: &'static str,
) -> Result<String, Error> {
    let name = program_name(program);
    let mut command = command(root, program);
    command.args(args);
    let output =
        crate::process::run_command(command, "", TIMEOUT, MAX_OUTPUT).map_err(|source| {
            Error::Run {
                program: name,
                operation,
                source,
            }
        })?;
    if !output.status.success() {
        return Err(Error::Failed {
            program: name,
            operation,
            details: crate::process::complaint(&output.stderr),
        });
    }
    if output.truncated {
        return Err(Error::Output {
            program: name,
            operation,
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `program` by its last path part, as messages name it.
pub(super) fn program_name(program: &'static str) -> &'static str {
    program.rsplit('/').next().unwrap_or(program)
}

/// `program` at `root`, set to run in `/` with a clean environment and
/// untranslated messages: nothing inherited, such as `APT_CONFIG`, can
/// change what it does.
pub(super) fn command(root: &Path, program: &str) -> Command {
    let mut command = Command::new(under(root, program));
    command
        .env_clear()
        .env("PATH", PATH)
        .env("LC_ALL", "C")
        .current_dir("/");
    command
}

/// The total size of the `.deb` files directly in `archives`; at least
/// that much when there were more entries than are read.
pub(super) fn deb_size(archives: &Path) -> Result<CacheSize, Error> {
    let read = |source| Error::Read {
        path: archives.to_owned(),
        source,
    };
    let mut bytes = 0u64;
    let mut complete = true;
    for (count, entry) in fs::read_dir(archives).map_err(read)?.enumerate() {
        if count >= MAX_FILES {
            complete = false;
            break;
        }
        let Ok(entry) = entry else {
            complete = false;
            continue;
        };
        if !entry.file_name().as_encoded_bytes().ends_with(b".deb") {
            continue;
        }
        match entry.metadata() {
            Ok(metadata) if metadata.is_file() => bytes = bytes.saturating_add(metadata.len()),
            Ok(_) => {}
            Err(_) => complete = false,
        }
    }
    Ok(if complete {
        CacheSize::Exact(bytes)
    } else {
        CacheSize::AtLeast(bytes)
    })
}

/// The bytes the journal files under `dirs` take on disk, from their
/// allocated blocks; listing a directory needs no permission to read the
/// files in it. `None` when no directory exists, or one could not be
/// listed in full.
pub(super) fn journal_blocks(dirs: &[PathBuf]) -> Option<u64> {
    let mut bytes = 0u64;
    let mut seen = 0usize;
    let mut any = false;
    for dir in dirs {
        let machines = match fs::read_dir(dir) {
            Ok(machines) => machines,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        any = true;
        for machine in machines {
            let machine = machine.ok()?;
            if !machine.file_type().ok()?.is_dir() {
                continue;
            }
            for file in fs::read_dir(machine.path()).ok()? {
                seen += 1;
                if seen > MAX_FILES {
                    return None;
                }
                let file = file.ok()?;
                let name = file.file_name();
                let name = name.as_encoded_bytes();
                if !(name.ends_with(b".journal") || name.ends_with(b".journal~")) {
                    continue;
                }
                let metadata = file.metadata().ok()?;
                if metadata.is_file() {
                    bytes = bytes.saturating_add(allocated(&metadata));
                }
            }
        }
    }
    any.then_some(bytes)
}

/// What a file takes on disk.
fn allocated(metadata: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    return std::os::unix::fs::MetadataExt::blocks(metadata).saturating_mul(512);
    #[cfg(not(unix))]
    metadata.len()
}
