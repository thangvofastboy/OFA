//! Running the system groups' commands as the administrator, through
//! pkexec: the only privileged code. Every command line comes from a pure
//! function here, from validated names only and with `--` before them, and
//! runs by absolute path with no shell, a clean environment, `/` as its
//! directory and nothing on its input. Each command asks for the password
//! itself, so a cancelled prompt fails that command only.
//!
//! A command is never stopped once it started: pkexec keeps one PID from
//! the prompt through dpkg's exec, so nothing can tell when it became root,
//! and dpkg must never be killed mid-transaction. At the time limit it is
//! asked to end once; once it belongs to root that fails with `EPERM`, and it
//! is waited on to its end. What it freed is measured again afterwards,
//! never taken from its exit code.

use super::{
    Changed, Freed, Item, Message, Outcome, Reason, Skipped, Target, local::Privileged,
    outcome::command_line,
};
use crate::cleanup::{
    CacheSize, ItemKind as Kind, MAX_OUTPUT, Size,
    system::{
        self as scan, APT_ARCHIVES, APT_GET, APT_MARK, DPKG, Entry, JOURNAL_DIRS, JOURNALCTL,
        PKEXEC, Part, SNAP, SNAP_FILES, Snap, UNAME,
    },
};
use std::{
    borrow::Borrow,
    collections::HashSet,
    fs,
    io::ErrorKind,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// pkexec's exit codes when the password was not given or not accepted.
const NOT_AUTHORIZED: [i32; 2] = [126, 127];
/// The most characters kept of a failed command's complaint, from its end,
/// where dpkg says what went wrong.
const MAX_TAIL: usize = 400;
/// How long an unprivileged check may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// The most bytes kept of what a command complained, from its end.
const MAX_STDERR: usize = 16 * 1024;
/// Keeps pkexec from asking for the password on the terminal: only the
/// desktop's own agent asks.
const NO_TEXT_AGENT: &str = "--disable-internal-agent";

#[derive(Clone, Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("could not check it again")]
    Check(#[source] Arc<scan::Error>),
    #[error("{program} failed: {details}")]
    Failed {
        details: String,
        program: &'static str,
    },
    #[error("its name is not one that may be passed on")]
    Invalid,
    #[error("{program} could not run")]
    Run {
        program: &'static str,
        #[source]
        source: Arc<crate::process::Error>,
    },
    #[error("it is still there after the command succeeded")]
    StillInstalled,
    // keep-sorted end
}

/// Why a system item stayed, before it becomes a [`Reason`]; one dpkg's
/// verdict is copied to each of its packages.
#[derive(Clone, Debug)]
pub(in crate::cleanup) enum Stayed {
    // keep-sorted start
    /// Another package manager holds its lock; nothing was changed.
    Busy,
    Cancelled,
    Changed(Changed),
    Failed(Error),
    NotAuthorized,
    // keep-sorted end
}

impl From<Error> for Stayed {
    fn from(error: Error) -> Self {
        Self::Failed(error)
    }
}

impl From<Stayed> for Reason {
    fn from(stayed: Stayed) -> Self {
        match stayed {
            Stayed::Busy => Self::PackageManagerBusy,
            Stayed::Cancelled => Self::Cancelled,
            Stayed::Changed(changed) => Self::Changed(changed),
            Stayed::Failed(error) => Self::Failed(error.into()),
            Stayed::NotAuthorized => Self::NotAuthorized,
        }
    }
}

/// `apt-get` deleting the downloaded packages.
pub(in crate::cleanup) fn apt_clean_args() -> [&'static str; 2] {
    [APT_GET, "clean"]
}

/// `dpkg` removing exactly `names`, never their dependents and never their
/// configuration. `None` when there is none, or any is not a valid package
/// name: nothing unvalidated is ever passed on.
pub(in crate::cleanup) fn dpkg_remove_args<'a>(
    names: impl IntoIterator<Item = &'a str>,
) -> Option<Vec<String>> {
    with_names(&[DPKG, "--remove", "--"], names)
}

/// `dpkg` printing what it knows of `names`, unprivileged and read-only.
pub(in crate::cleanup) fn dpkg_status_args<'a>(
    names: impl IntoIterator<Item = &'a str>,
) -> Option<Vec<String>> {
    with_names(&["-s", "--"], names)
}

/// `snap` removing one disabled revision, from the struct's own fields;
/// `None` unless both are valid.
pub(in crate::cleanup) fn snap_remove_args(snap: &Snap) -> Option<[String; 5]> {
    (scan::valid_snap(&snap.name) && scan::valid_revision(&snap.revision)).then(|| {
        [
            SNAP.to_owned(),
            "remove".to_owned(),
            format!("--revision={}", snap.revision),
            "--".to_owned(),
            snap.name.clone(),
        ]
    })
}

/// What pkexec is given to run `args`: never its own terminal agent.
pub(in crate::cleanup) fn pkexec_args<S: AsRef<str>>(args: &[S]) -> Vec<&str> {
    std::iter::once(NO_TEXT_AGENT)
        .chain(args.iter().map(AsRef::as_ref))
        .collect()
}

/// `journalctl` deleting archived files until the journal fits
/// [`scan::JOURNAL_KEEP`].
pub(in crate::cleanup) fn journal_vacuum_args() -> [&'static str; 2] {
    [JOURNALCTL, "--vacuum-size=200M"]
}

fn with_names<'a>(fixed: &[&str], names: impl IntoIterator<Item = &'a str>) -> Option<Vec<String>> {
    let mut args: Vec<String> = fixed.iter().map(|arg| (*arg).to_owned()).collect();
    let before = args.len();
    for name in names {
        if !scan::valid_package(name) {
            return None;
        }
        args.push(name.to_owned());
    }
    (args.len() > before).then_some(args)
}

/// What one command's end means: pkexec's 126 and 127 are a password not
/// given, a held lock changed nothing, and anything else nonzero failed
/// with the end of what it complained.
pub(in crate::cleanup) fn ended(
    program: &'static str,
    code: Option<i32>,
    stderr: &[u8],
) -> Result<(), Stayed> {
    match code {
        Some(0) => Ok(()),
        Some(code) if NOT_AUTHORIZED.contains(&code) => Err(Stayed::NotAuthorized),
        _ if locked(stderr) => Err(Stayed::Busy),
        _ => Err(Stayed::Failed(Error::Failed {
            details: tail(stderr),
            program,
        })),
    }
}

/// Whether `stderr` says dpkg's or apt's lock is held by another process.
fn locked(stderr: &[u8]) -> bool {
    let text = String::from_utf8_lossy(stderr);
    [
        "lock was locked by another process",
        "database is locked by another process",
        "Could not get lock",
        "Unable to acquire the dpkg frontend lock",
    ]
    .iter()
    .any(|said| text.contains(said))
}

/// The last [`MAX_TAIL`] characters of `stderr` as one line, without
/// controls.
pub(in crate::cleanup) fn tail(stderr: &[u8]) -> String {
    let line: Vec<char> = String::from_utf8_lossy(stderr)
        .split_whitespace()
        .flat_map(|word| std::iter::once(' ').chain(word.chars()))
        .skip(1)
        .filter(|c| !c.is_control())
        .collect();
    line[line.len().saturating_sub(MAX_TAIL)..].iter().collect()
}

/// How far dpkg got with a package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cleanup) enum State {
    /// Halfway through a change: neither installed nor removed.
    Half,
    Installed,
    /// Gone, or only its configuration files are left.
    Removed,
}

/// One package as `dpkg -s` prints it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::cleanup) struct Stanza {
    pub(in crate::cleanup) arch: Option<String>,
    pub(in crate::cleanup) package: String,
    /// `Installed-Size`, in bytes.
    pub(in crate::cleanup) size: Option<u64>,
    pub(in crate::cleanup) state: State,
}

/// Every stanza of `dpkg -s`, read from its `Status:` line: the exit code
/// is no use, since it is 0 for a package left with its configuration too.
/// A stanza without a `Status:` line counts as halfway.
pub(in crate::cleanup) fn parse_status(stdout: &str) -> Vec<Stanza> {
    stdout
        .split("\n\n")
        .filter_map(|block| {
            let mut stanza = Stanza {
                arch: None,
                package: String::new(),
                size: None,
                state: State::Half,
            };
            for line in block.lines() {
                let Some((field, value)) = line.split_once(':') else {
                    continue;
                };
                let value = value.trim();
                match field {
                    "Package" => stanza.package = value.to_owned(),
                    "Architecture" => stanza.arch = Some(value.to_owned()),
                    "Installed-Size" => {
                        stanza.size = value
                            .parse::<u64>()
                            .ok()
                            .and_then(|kib| kib.checked_mul(1024));
                    }
                    "Status" => {
                        stanza.state = match value.split_whitespace().last() {
                            Some("installed") => State::Installed,
                            Some("config-files" | "not-installed") => State::Removed,
                            _ => State::Half,
                        };
                    }
                    _ => {}
                }
            }
            scan::valid_package(&stanza.package).then_some(stanza)
        })
        .collect()
}

/// The stanzas `name` means: the package's under any architecture, or only
/// the one a `:ARCH` qualifier names.
fn stanzas<'a>(stanzas: &'a [Stanza], name: &'a str) -> impl Iterator<Item = &'a Stanza> {
    stanzas.iter().filter(move |stanza| {
        stanza.package == name
            || stanza.arch.as_deref().is_some_and(|arch| {
                name.strip_suffix(arch)
                    .and_then(|rest| rest.strip_suffix(':'))
                    == Some(stanza.package.as_str())
            })
    })
}

/// Whether `name` is gone: every stanza of it removed, or dpkg knowing
/// none at all.
pub(in crate::cleanup) fn removed(status: &[Stanza], name: &str) -> bool {
    stanzas(status, name).all(|stanza| stanza.state == State::Removed)
}

/// Why `name` may no longer go, checked just before dpkg runs: it must
/// still be one autoremove would remove, not one installed by hand, and not
/// the running kernel's; no kernel at all when the running one is unknown.
pub(in crate::cleanup) fn refused(
    name: &str,
    autoremovable: &HashSet<String>,
    manual: &HashSet<String>,
    release: Option<&str>,
) -> Option<Stayed> {
    let kernel = match release {
        Some(release) => scan::of_release(name, release),
        None => scan::is_kernel(name),
    };
    if !scan::valid_package(name) {
        Some(Stayed::Failed(Error::Invalid))
    } else if manual.contains(name) {
        Some(Stayed::Changed(Changed::Manual))
    } else if !autoremovable.contains(name) {
        Some(Stayed::Changed(Changed::NotAutoremovable))
    } else if kernel {
        Some(Stayed::Changed(Changed::RunningKernel))
    } else {
        None
    }
}

/// Its group, for a system entry.
fn part(target: &Target) -> Option<Part> {
    let Target::System(entry) = target else {
        return None;
    };
    Some(match entry {
        Entry::AptCache(_) => Part::AptCache,
        Entry::Journal(_) => Part::Journal,
        Entry::Package(_) => Part::Packages,
        Entry::Snap(_) => Part::Snaps,
    })
}

/// `items` as the commands they need, in [`Part`] order: every package in
/// one dpkg, each other item in a command of its own. What is not a
/// system item comes back apart.
fn commands<T: Borrow<Item>>(items: impl IntoIterator<Item = T>) -> (Vec<(Part, Vec<T>)>, Vec<T>) {
    let mut commands: Vec<(Part, Vec<T>)> = Vec::new();
    let mut other = Vec::new();
    for item in items {
        let Some(part) = part(item.borrow().target()) else {
            other.push(item);
            continue;
        };
        match commands
            .iter_mut()
            .find(|(of, _)| *of == Part::Packages && part == Part::Packages)
        {
            Some((_, packages)) => packages.push(item),
            None => commands.push((part, vec![item])),
        }
    }
    commands.sort_by_key(|(part, _)| Part::ALL.iter().position(|of| of == part));
    (commands, other)
}

/// How many password prompts removing `items` asks: one per command.
pub(crate) fn prompts(items: &[Item]) -> usize {
    commands(items).0.len()
}

/// Runs the system items of `items` after everything in process, in
/// [`Part`] order, reporting them as `done` onwards of `total`.
/// `cancelled` stops it before a command starts, never during one.
pub(super) fn remove(
    items: Vec<Item>,
    mut done: usize,
    total: usize,
    privileged: Privileged<'_>,
    cancelled: &AtomicBool,
    progress: &mut impl FnMut(Message),
    outcome: &mut Outcome,
) {
    let (commands, other) = commands(items);
    outcome
        .skipped
        .extend(other.into_iter().map(|item| Skipped {
            item,
            reason: Reason::Unsupported,
        }));
    for (part, items) in commands {
        let Some(first) = items.first().cloned() else {
            continue;
        };
        progress(Message::Next {
            done,
            item: first.clone(),
            total,
        });
        done += items.len();
        if cancelled.load(Ordering::Relaxed) {
            outcome
                .skipped
                .extend(items.into_iter().map(|item| Skipped {
                    item,
                    reason: Reason::Cancelled,
                }));
            continue;
        }
        let mut running = |command| {
            progress(Message::Running {
                command,
                item: first.clone(),
            });
        };
        let verdicts = match part {
            Part::Packages => packages(items, privileged, cancelled, &mut running),
            _ => items
                .into_iter()
                .map(|item| {
                    let verdict = single(&item, privileged, cancelled, &mut running);
                    (item, verdict)
                })
                .collect(),
        };
        for (item, verdict) in verdicts {
            match verdict {
                Ok(freed) => outcome.record(item, freed),
                Err(stayed) => outcome.skipped.push(Skipped {
                    item,
                    reason: stayed.into(),
                }),
            }
        }
    }
}

impl Privileged<'_> {
    /// Runs `args` through pkexec, telling `running` its line first and
    /// `None` once it ended, unless `cancelled` by then. The window reads
    /// the line and sets `cancelled` under one lock, so either it sees the
    /// line and stays open, or the flag is seen here and nothing starts.
    /// Nothing it writes goes through a pipe, which would die with this
    /// process and could stop dpkg halfway.
    fn run<S: AsRef<str>>(
        self,
        program: &'static str,
        args: &[S],
        cancelled: &AtomicBool,
        running: &mut impl FnMut(Option<String>),
    ) -> Result<(), Stayed> {
        running(Some(command_line("pkexec", args.iter().map(AsRef::as_ref))));
        if cancelled.load(Ordering::Acquire) {
            running(None);
            return Err(Stayed::Cancelled);
        }
        let mut command = scan::command(self.root, PKEXEC);
        command.args(pkexec_args(args));
        let ran = crate::process::run_unpiped(command, self.timeout, MAX_STDERR, self.kill);
        running(None);
        match ran {
            Ok(ended_as) => ended(program, ended_as.status.code(), &ended_as.stderr),
            // Only a command still the user's can be ended: it was waiting
            // at the password prompt and never became root.
            Err(crate::process::Error::TimedOut) => Err(Stayed::NotAuthorized),
            Err(source) => Err(Stayed::Failed(Error::Run {
                program,
                source: Arc::new(source),
            })),
        }
    }
}

/// The apt cache, a snap revision, or the journal: one command each.
fn single(
    item: &Item,
    privileged: Privileged<'_>,
    cancelled: &AtomicBool,
    running: &mut impl FnMut(Option<String>),
) -> Result<Freed, Stayed> {
    let root = privileged.root;
    let Target::System(entry) = item.target() else {
        return Err(Error::Invalid.into());
    };
    match entry {
        Entry::AptCache(scanned) => {
            let archives = scan::under(root, APT_ARCHIVES);
            let before = scan::deb_size(&archives).unwrap_or(*scanned);
            privileged.run("apt-get", &apt_clean_args(), cancelled, running)?;
            Ok(apt_freed(before, scan::deb_size(&archives).ok()))
        }
        Entry::Journal(reclaimable) => {
            let dirs = JOURNAL_DIRS.map(|dir| scan::under(root, dir));
            let before = scan::journal_blocks(&dirs);
            privileged.run("journalctl", &journal_vacuum_args(), cancelled, running)?;
            Ok(match (before, scan::journal_blocks(&dirs)) {
                (Some(before), Some(after)) => {
                    measured(Kind::Journal, before.saturating_sub(after), true)
                }
                // The scan's estimate, which `size_bound` makes an upper bound.
                _ => measured(Kind::Journal, *reclaimable, false),
            })
        }
        Entry::Package(_) => Err(Error::Invalid.into()),
        Entry::Snap(snap) => {
            let args = snap_remove_args(snap).ok_or(Error::Invalid)?;
            let listed = scan::run(root, SNAP, &scan::snap_list_args(), "list snap revisions")
                .map_err(|error| Error::Check(Arc::new(error)))?;
            let disabled = scan::parse_disabled_snaps(&listed)
                .into_iter()
                .any(|(name, revision)| name == snap.name && revision == snap.revision);
            if !disabled {
                return Err(Stayed::Changed(Changed::SnapActive));
            }
            privileged.run("snap", &args[..], cancelled, running)?;
            let file =
                scan::under(root, SNAP_FILES).join(format!("{}_{}.snap", snap.name, snap.revision));
            match fs::symlink_metadata(file) {
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    Ok(snap_freed(snap.size, true))
                }
                // snapd keeps a revision's file until the revision is gone.
                Ok(_) => Err(Error::StillInstalled.into()),
                Err(_) => Ok(snap_freed(snap.size, false)),
            }
        }
    }
}

fn measured(kind: Kind, bytes: u64, exact: bool) -> Freed {
    Freed::of(kind, Some(Size { bytes, exact }))
}

fn snap_freed(size: Option<u64>, exact: bool) -> Freed {
    Freed::of(Kind::SnapRevision, size.map(|bytes| Size { bytes, exact }))
}

/// What `apt-get clean` freed: the archives `before` less those `after`.
/// When they cannot be read again it freed at most what was there, an upper
/// bound, unless `before` itself was only a lower bound.
pub(in crate::cleanup) fn apt_freed(before: CacheSize, after: Option<CacheSize>) -> Freed {
    let partial = |size: CacheSize| matches!(size, CacheSize::AtLeast(_));
    match after {
        // A lower-bound `before` makes the difference a lower bound; a
        // lower-bound `after` makes it an upper bound.
        Some(after) => Freed {
            at_least: partial(before),
            bytes: before.bytes().saturating_sub(after.bytes()),
            up_to: partial(after),
        },
        None => Freed {
            at_least: partial(before),
            bytes: before.bytes(),
            up_to: true,
        },
    }
}

/// What removing a package freed, by dpkg's `Installed-Size`: an upper
/// bound, since `--remove` keeps its configuration files and the size is
/// the packager's estimate of what it installs. Unknown is at least nothing.
pub(in crate::cleanup) fn package_freed(installed: Option<u64>) -> Freed {
    Freed {
        at_least: installed.is_none(),
        bytes: installed.unwrap_or_default(),
        up_to: installed.is_some(),
    }
}

/// Every ticked package in one `dpkg --remove`, after checking each again;
/// each then goes by what `dpkg -s` says of it.
fn packages(
    items: Vec<Item>,
    privileged: Privileged<'_>,
    cancelled: &AtomicBool,
    running: &mut impl FnMut(Option<String>),
) -> Vec<(Item, Result<Freed, Stayed>)> {
    let root = privileged.root;
    let name = |item: &Item| match item.target() {
        Target::System(Entry::Package(package)) => package.name.clone(),
        _ => String::new(),
    };
    let recheck = recheck(root);
    let mut verdicts = Vec::new();
    let mut going = Vec::new();
    for item in items {
        let refusal = match &recheck {
            Ok((autoremovable, manual, release)) => {
                refused(&name(&item), autoremovable, manual, release.as_deref())
            }
            Err(error) => Some(Error::Check(error.clone()).into()),
        };
        match refusal {
            Some(error) => verdicts.push((item, Err(error))),
            None => going.push(item),
        }
    }
    let names: Vec<String> = going.iter().map(name).collect();
    let Some(args) = dpkg_remove_args(names.iter().map(String::as_str)) else {
        return verdicts;
    };
    let before = status(root, &names).unwrap_or_default();
    let ran = privileged.run("dpkg", args.as_slice(), cancelled, running);
    // dpkg never ran, or changed nothing: a package gone since was removed
    // by someone else, never freed here.
    if let Err(stayed @ (Stayed::Busy | Stayed::Cancelled | Stayed::NotAuthorized)) = &ran {
        verdicts.extend(going.into_iter().map(|item| (item, Err(stayed.clone()))));
        return verdicts;
    }
    let after = status(root, &names);
    for (item, name) in going.into_iter().zip(&names) {
        let verdict = match (&after, &ran) {
            (Ok(after), _) if removed(after, name) => {
                let size = stanzas(&before, name)
                    .filter_map(|stanza| stanza.size)
                    .max();
                Ok(package_freed(size))
            }
            (_, Err(stayed)) => Err(stayed.clone()),
            (Ok(_), Ok(())) => Err(Error::StillInstalled.into()),
            (Err(error), Ok(())) => Err(Error::Check(error.clone()).into()),
        };
        verdicts.push((item, verdict));
    }
    verdicts
}

/// What autoremove would remove now, what is installed by hand, and the
/// running kernel's release, each read again unprivileged.
type Recheck = (HashSet<String>, HashSet<String>, Option<String>);

fn recheck(root: &Path) -> Result<Recheck, Arc<scan::Error>> {
    let simulated = scan::run(
        root,
        APT_GET,
        &scan::apt_simulate_args(),
        "simulate autoremove",
    )?;
    let manual = scan::run(
        root,
        APT_MARK,
        &scan::apt_manual_args(),
        "list manual packages",
    )?;
    // A release that cannot be read lets no kernel go.
    let release = scan::run(
        root,
        UNAME,
        &scan::kernel_release_args(),
        "read the kernel release",
    )
    .ok()
    .and_then(|stdout| scan::parse_release(&stdout));
    Ok((
        scan::parse_autoremove(&simulated).into_iter().collect(),
        scan::parse_manual(&manual),
        release,
    ))
}

/// What `dpkg -s` says of `names`. It exits 1 when it knows one of them
/// not at all, which is a removed package too.
fn status(root: &Path, names: &[String]) -> Result<Vec<Stanza>, Arc<scan::Error>> {
    let operation = "read package states";
    let args = dpkg_status_args(names.iter().map(String::as_str)).unwrap_or_default();
    let mut command = scan::command(root, DPKG);
    command.args(&args);
    let output =
        crate::process::run_command(command, "", CHECK_TIMEOUT, MAX_OUTPUT).map_err(|source| {
            scan::Error::Run {
                program: "dpkg",
                operation,
                source,
            }
        })?;
    if !matches!(output.status.code(), Some(0 | 1)) {
        return Err(Arc::new(scan::Error::Failed {
            program: "dpkg",
            operation,
            details: crate::process::complaint(&output.stderr),
        }));
    }
    if output.truncated {
        return Err(Arc::new(scan::Error::Output {
            program: "dpkg",
            operation,
        }));
    }
    Ok(parse_status(&String::from_utf8_lossy(&output.stdout)))
}
