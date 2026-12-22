//! The one pkexec batch: each part's items checked again before it, the
//! command line chosen for it, and each item judged by what is measured
//! once it ended.

use super::{
    Batch, CHECK_TIMEOUT, Error, MAX_STDERR, PreparedPackages, PreparedSnap, Stanza, Stayed,
    apt_clean_args, apt_freed, dpkg_remove_args, dpkg_status_args, ended, journal_vacuum_args,
    package_freed, parse_status, pkexec_args, refused, removed, snap_remove_args, stanzas,
    sweep::sweep_freed,
};
use crate::cleanup::{
    ItemKind as Kind, MAX_OUTPUT, Size, polkit,
    remove::{
        Changed, Freed, Item, Message, Outcome, Reason, Skipped, Target, local::Privileged,
        outcome::command_line,
    },
    system::{
        self as scan, APT_GET, APT_MARK, DPKG, Entry, PKEXEC, Part, SNAP, SNAP_FILES, Snap, UNAME,
    },
};
use std::{
    collections::HashSet,
    fs,
    io::ErrorKind,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) fn prepare_packages(
    root: &Path,
    items: Vec<Item>,
    outcome: &mut Outcome,
) -> Option<PreparedPackages> {
    let name_of = |item: &Item| match item.target() {
        Target::System(Entry::Package(package)) => package.name.clone(),
        _ => String::new(),
    };
    let recheck = recheck(root);
    let mut going = Vec::new();
    for item in items {
        let refusal = match &recheck {
            Ok((autoremovable, manual, release)) => {
                refused(&name_of(&item), autoremovable, manual, release.as_deref())
            }
            Err(error) => Some(Error::Check(error.clone()).into()),
        };
        match refusal {
            Some(stayed) => outcome.skipped.push(Skipped {
                item,
                reason: stayed.into(),
            }),
            None => going.push(item),
        }
    }
    let names: Vec<String> = going.iter().map(name_of).collect();
    dpkg_remove_args(names.iter().map(String::as_str))?;
    let before = status(root, &names).unwrap_or_default();
    Some(PreparedPackages {
        before,
        items: going,
        names,
    })
}

pub(super) fn prepare_snaps(
    root: &Path,
    items: Vec<Item>,
    snaps: &mut Vec<PreparedSnap>,
    outcome: &mut Outcome,
) {
    for item in items {
        let Target::System(Entry::Snap(snap)) = item.target() else {
            outcome.skipped.push(Skipped {
                item,
                reason: Reason::from(Stayed::Failed(Error::Invalid)),
            });
            continue;
        };
        if snap_remove_args(snap).is_none() {
            outcome.skipped.push(Skipped {
                item,
                reason: Reason::from(Stayed::Failed(Error::Invalid)),
            });
            continue;
        }
        let listed = scan::run(root, SNAP, &scan::snap_list_args(), "list snap revisions")
            .map_err(|error| Stayed::Failed(Error::Check(Arc::new(error))));
        match listed {
            Ok(stdout) => {
                let disabled = scan::parse_disabled_snaps(&stdout)
                    .into_iter()
                    .any(|(name, revision)| name == snap.name && revision == snap.revision);
                if !disabled {
                    outcome.skipped.push(Skipped {
                        item,
                        reason: Reason::Changed(Changed::SnapActive),
                    });
                    continue;
                }
                snaps.push(PreparedSnap {
                    item: item.clone(),
                    name: snap.name.clone(),
                    revision: snap.revision.clone(),
                    size: snap.size,
                });
            }
            Err(stayed) => outcome.skipped.push(Skipped {
                item,
                reason: stayed.into(),
            }),
        }
    }
}

fn batch_flags(batch: &Batch) -> Option<Vec<String>> {
    let pkg_names = batch
        .packages
        .as_ref()
        .map(|p| p.names.as_slice())
        .unwrap_or(&[]);
    let snap_refs: Vec<(&str, &str)> = batch
        .snaps
        .iter()
        .map(|s| (s.name.as_str(), s.revision.as_str()))
        .collect();
    let sweeps: Vec<Part> = batch.sweeps.iter().map(|sweep| sweep.part).collect();
    polkit::batch_args(&polkit::Ops {
        apt_clean: batch.apt.is_some(),
        journal: batch.journal.is_some(),
        packages: pkg_names,
        snaps: &snap_refs,
        sweeps: &sweeps,
    })
}

/// The one program a batch of one op runs without the helper; `None` for
/// any other batch. A sweep never runs outside the helper, which checks its
/// directory as root first.
pub(super) fn single_program_args(batch: &Batch) -> Option<(&'static str, Vec<String>)> {
    if !batch.sweeps.is_empty() || batch.op_count() != 1 {
        return None;
    }
    if batch.apt.is_some() {
        return Some((
            "apt-get",
            apt_clean_args().into_iter().map(str::to_owned).collect(),
        ));
    }
    if let Some(pkgs) = &batch.packages {
        let args = dpkg_remove_args(pkgs.names.iter().map(String::as_str))?;
        return Some(("dpkg", args));
    }
    if let Some(snap) = batch.snaps.first() {
        let args = snap_remove_args(&Snap {
            name: snap.name.clone(),
            revision: snap.revision.clone(),
            size: snap.size,
        })?;
        return Some(("snap", args.into_iter().collect()));
    }
    if batch.journal.is_some() {
        return Some((
            "journalctl",
            journal_vacuum_args()
                .into_iter()
                .map(str::to_owned)
                .collect(),
        ));
    }
    None
}

fn inline_batch_args(flags: &[String]) -> (Vec<String>, String) {
    let mut args = vec![
        "/bin/sh".to_owned(),
        "-c".to_owned(),
        polkit::inline_batch_script().to_owned(),
        "ofa-cleanup".to_owned(),
    ];
    args.extend(flags.iter().cloned());
    let display = command_line(
        "pkexec",
        std::iter::once("ofa-cleanup-batch").chain(flags.iter().map(String::as_str)),
    );
    (args, display)
}

pub(super) fn run_batch(
    batch: &Batch,
    privileged: Privileged<'_>,
    remember_polkit: bool,
    first_item: &Item,
    cancelled: &AtomicBool,
    progress: &mut impl FnMut(Message),
) -> Result<(), Stayed> {
    let Some(flags) = batch_flags(batch) else {
        return Err(Stayed::Failed(Error::Invalid));
    };
    let mut _stage: Option<polkit::PolkitStage> = None;
    let helper_ready = polkit::helper_installed(privileged.root);
    // An older helper's rule may let any helper call through without a
    // password; replace it with the current, narrower one.
    let upgrade = polkit::stale_helper_installed(privileged.root);
    let (program, args, display_line): (&'static str, Vec<String>, String) = if helper_ready {
        let mut args = vec![polkit::HELPER_PATH.to_owned()];
        args.extend(flags);
        let display = command_line("pkexec", args.iter().map(String::as_str));
        ("cleanup", args, display)
    } else if (remember_polkit || upgrade)
        && let Ok(stage) = polkit::stage_files()
    {
        let mut args = vec![
            "/bin/sh".to_owned(),
            "-c".to_owned(),
            polkit::install_and_run_script().to_owned(),
            "ofa-cleanup".to_owned(),
            stage.helper_path.clone(),
            stage.policy_path.clone(),
            stage.rules_path.clone(),
        ];
        args.extend(flags.iter().cloned());
        let display = command_line(
            "pkexec",
            std::iter::once(polkit::HELPER_PATH).chain(flags.iter().map(String::as_str)),
        );
        _stage = Some(stage);
        ("cleanup", args, display)
    } else if let Some((prog, single)) = single_program_args(batch) {
        let display = command_line("pkexec", single.iter().map(String::as_str));
        (prog, single, display)
    } else {
        let (args, display) = inline_batch_args(&flags);
        ("cleanup", args, display)
    };

    let mut running = |command| {
        progress(Message::Running {
            command,
            item: first_item.clone(),
        });
    };
    privileged.run_with_display(program, &args, display_line, cancelled, &mut running)
}

pub(super) fn finish_batch(
    root: &Path,
    batch: Batch,
    ran: Result<(), Stayed>,
    outcome: &mut Outcome,
) {
    let early_halt = match &ran {
        Err(stayed @ (Stayed::Cancelled | Stayed::NotAuthorized)) => Some(stayed.clone()),
        _ => None,
    };

    if let Some(apt) = batch.apt {
        let verdict = if let Some(stayed) = early_halt.clone() {
            Err(stayed)
        } else if let Err(stayed) = &ran {
            Err(stayed.clone())
        } else {
            Ok(apt_freed(apt.before, scan::deb_size(&apt.archives).ok()))
        };
        record_verdict(apt.item, verdict, outcome);
    }

    if let Some(packages) = batch.packages {
        if let Some(stayed) = early_halt.clone() {
            for item in packages.items {
                record_verdict(item, Err(stayed.clone()), outcome);
            }
        } else if matches!(ran, Err(Stayed::Busy)) {
            for item in packages.items {
                record_verdict(item, Err(Stayed::Busy), outcome);
            }
        } else {
            let after = status(root, &packages.names);
            for (item, name) in packages.items.into_iter().zip(&packages.names) {
                let verdict = match (&after, &ran) {
                    (Ok(after), _) if removed(after, name) => {
                        let size = stanzas(&packages.before, name)
                            .filter_map(|stanza| stanza.size)
                            .max();
                        Ok(package_freed(size))
                    }
                    (_, Err(stayed)) => Err(stayed.clone()),
                    (Ok(_), Ok(())) => Err(Error::StillInstalled.into()),
                    (Err(error), Ok(())) => Err(Error::Check(error.clone()).into()),
                };
                record_verdict(item, verdict, outcome);
            }
        }
    }

    for snap in batch.snaps {
        let verdict = if let Some(stayed) = early_halt.clone() {
            Err(stayed)
        } else {
            let file =
                scan::under(root, SNAP_FILES).join(format!("{}_{}.snap", snap.name, snap.revision));
            match (fs::symlink_metadata(file), &ran) {
                (Err(error), _) if error.kind() == ErrorKind::NotFound => {
                    Ok(snap_freed(snap.size, true))
                }
                (Ok(_), Ok(())) => Err(Error::StillInstalled.into()),
                (_, Err(stayed)) => Err(stayed.clone()),
                (Err(_), Ok(())) => Ok(snap_freed(snap.size, false)),
            }
        };
        record_verdict(snap.item, verdict, outcome);
    }

    // The helper keeps one exit status for the whole batch: `find` exits 1
    // over one file it could not delete after deleting the rest, and a later
    // op failing fails them all. So after a batch error that was no early
    // halt, a sweep or the journal whose second reading shows it shrank is
    // reported with what went; one that shows nothing gone keeps the error.
    if let Some(journal) = batch.journal {
        let verdict = if let Some(stayed) = early_halt.clone() {
            Err(stayed)
        } else if let Err(stayed) = &ran {
            match (journal.before, scan::journal_blocks(&journal.dirs)) {
                (Some(before), Some(after)) if after < before => {
                    Ok(measured(Kind::Journal, before - after, true))
                }
                _ => Err(stayed.clone()),
            }
        } else {
            Ok(
                match (journal.before, scan::journal_blocks(&journal.dirs)) {
                    (Some(before), Some(after)) => {
                        measured(Kind::Journal, before.saturating_sub(after), true)
                    }
                    _ => measured(Kind::Journal, journal.reclaimable, false),
                },
            )
        };
        record_verdict(journal.item, verdict, outcome);
    }

    for sweep in batch.sweeps {
        let verdict = match (&ran, &early_halt) {
            (Ok(()), _) => Ok(sweep_freed(root, &sweep)),
            (Err(_), Some(stayed)) => Err(stayed.clone()),
            (Err(stayed), None) => {
                // Only a measured drop counts: an unknown `after` is not one.
                let freed = sweep_freed(root, &sweep);
                if freed.bytes > 0 && !freed.up_to {
                    Ok(freed)
                } else {
                    Err(stayed.clone())
                }
            }
        };
        record_verdict(sweep.item, verdict, outcome);
    }
}

fn record_verdict(item: Item, verdict: Result<Freed, Stayed>, outcome: &mut Outcome) {
    match verdict {
        Ok(freed) => outcome.record(item, freed),
        Err(stayed) => outcome.skipped.push(Skipped {
            item,
            reason: stayed.into(),
        }),
    }
}

impl Privileged<'_> {
    /// Runs `args` through pkexec, telling `running` `display` first and
    /// `None` once it ended, unless `cancelled` by then. The window reads
    /// the line and sets `cancelled` under one lock, so either it sees the
    /// line and stays open, or the flag is seen here and nothing starts.
    /// Nothing it writes goes through a pipe, which would die with this
    /// process and could stop dpkg halfway.
    fn run_with_display<S: AsRef<str>>(
        self,
        program: &'static str,
        args: &[S],
        display: String,
        cancelled: &AtomicBool,
        running: &mut impl FnMut(Option<String>),
    ) -> Result<(), Stayed> {
        running(Some(display));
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

fn measured(kind: Kind, bytes: u64, exact: bool) -> Freed {
    Freed::of(kind, Some(Size { bytes, exact }))
}

fn snap_freed(size: Option<u64>, exact: bool) -> Freed {
    Freed::of(Kind::SnapRevision, size.map(|bytes| Size { bytes, exact }))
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
