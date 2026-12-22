//! The system groups' removal on a stand-in machine: every program is a
//! stub under a private root, and the stub pkexec only logs what it was
//! asked to run and plays its effect. Nothing real runs as the
//! administrator here.
use super::*;
use crate::cleanup::{
    FreedGroup,
    docker::Environment,
    remove::{
        Changed, Item, Message, Outcome, Privileged, Reason, Selection, SystemRemoveError, Target,
        Tools, remove_with,
    },
    system::{APT_GET, APT_MARK, DPKG, Entry, PKEXEC, Package, Part, SNAP, Snap, UNAME},
};
use crate::pull_request::PullRequest;
use std::{
    os::unix::fs::MetadataExt,
    process::Child,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const SIMULATED: &str = "NOTE: This is only a simulation!\nRemv libold1 [1.0]\nRemv libold2 [1.0]\nRemv handmade [1]\nRemv linux-image-6.8.0-40-generic [6.8.0-40.40]\nRemv linux-image-6.8.0-45-generic [6.8.0-45.45]\n";
const LISTED: &str = "Name Version Rev Tracking Publisher Notes\ncore20 1 1974 latest/stable canonical** base,disabled\ncore20 2 2015 latest/stable canonical** base\ncore22 1 100 latest/stable canonical** base\n";
const PATH_ENV: &str = "/usr/sbin:/usr/bin:/sbin:/bin|C||/";

/// A stand-in machine: stubs for every program, an apt cache of 12 bytes,
/// a 7 byte snap file, and a journal with one archived file.
struct Machine {
    _temp: tempfile::TempDir,
    root: PathBuf,
}

impl Machine {
    fn new() -> Self {
        let temp = crate::test_tempdir::private_tempdir().unwrap();
        let root = temp.path().to_owned();
        let at = |path: &str| root.join(path.trim_start_matches('/'));
        let quoted = root.display().to_string();
        // Each unprivileged program logs itself and prints `NAME.out`; one
        // without its file fails.
        for program in [APT_GET, APT_MARK, SNAP, UNAME] {
            let name = program.rsplit('/').next().unwrap();
            stub(
                &at(program),
                &format!(
                    "echo \"{program} $*\" >> '{quoted}/run.log'\n[ -f '{quoted}/{name}.out' ] || exit 1\ncat '{quoted}/{name}.out'\n"
                ),
            );
        }
        // `dpkg -s -- NAMES`: removed ones as config files left, or as
        // unknown once `purge` exists.
        stub(
            &at(DPKG),
            &format!(
                "echo \"{DPKG} $*\" >> '{quoted}/run.log'\nshift 2\ncode=0\nfor name in \"$@\"; do\n  if [ -f '{quoted}/removed/'\"$name\" ]; then\n    if [ -f '{quoted}/purge' ]; then echo \"dpkg-query: package '$name' is not installed\" >&2; code=1\n    else printf 'Package: %s\\nStatus: deinstall ok config-files\\n\\n' \"$name\"; fi\n  else printf 'Package: %s\\nStatus: install ok installed\\nInstalled-Size: 100\\n\\n' \"$name\"; fi\ndone\nexit $code\n"
            ),
        );
        stub(
            &at(PKEXEC),
            &format!(
                r#"[ "$1" = --disable-internal-agent ] || exit 99
shift
for fd in 0 1 2; do [ -p /proc/self/fd/$fd ] && echo "$fd" >> '{quoted}/pipes'; done
if [ "$1" = /bin/sh ]; then
  shift 4
  echo "ofa-cleanup-batch $*" >> '{quoted}/pkexec.log'
elif [ "$1" = /usr/local/libexec/ofa-cleanup-helper ]; then
  shift
  echo "ofa-cleanup-helper $*" >> '{quoted}/pkexec.log'
else
  echo "$*" >> '{quoted}/pkexec.log'
fi
echo "$PATH|$LC_ALL|$HOME|$(pwd)" >> '{quoted}/pkexec.env'
[ -f '{quoted}/pkexec.sleep' ] && sleep "$(cat '{quoted}/pkexec.sleep')"
code=0
[ -f '{quoted}/pkexec.exit' ] && code=$(cat '{quoted}/pkexec.exit')
[ -f '{quoted}/pkexec.stderr' ] && cat '{quoted}/pkexec.stderr' >&2
if [ "$code" = 0 ] || [ -f '{quoted}/pkexec.partial' ]; then
  case "$1" in
    /usr/bin/apt-get) rm -f '{quoted}'/var/cache/apt/archives/*.deb ;;
    /usr/bin/dpkg) shift 3; for name in "$@"; do touch '{quoted}/removed/'"$name"; [ -f '{quoted}/pkexec.partial' ] && break; done ;;
    /usr/bin/snap) rm -f '{quoted}/var/lib/snapd/snaps/'"$5"_"${{3#--revision=}}".snap ;;
    /usr/bin/journalctl) rm -f '{quoted}'/var/log/journal/m/*@*.journal ;;
    --apt-clean|--dpkg-start|--snap-remove|--journal-vacuum)
      while [ "$#" -gt 0 ]; do
        case "$1" in
          --apt-clean) shift; rm -f '{quoted}'/var/cache/apt/archives/*.deb ;;
          --journal-vacuum) shift; rm -f '{quoted}'/var/log/journal/m/*@*.journal ;;
          --snap-remove) rm -f '{quoted}/var/lib/snapd/snaps/'"$2"_"$3".snap; shift 3 ;;
          --dpkg-start) shift; while [ "$#" -gt 0 ] && [ "$1" != --dpkg-end ]; do touch '{quoted}/removed/'"$1"; [ -f '{quoted}/pkexec.partial' ] && break; shift; done; [ "$1" = --dpkg-end ] && shift ;;
          *) shift ;;
        esac
      done
      ;;
  esac
fi
exit "$code"
"#
            ),
        );
        fs::create_dir_all(at("removed")).unwrap();
        fs::create_dir_all(at("var/cache/apt/archives")).unwrap();
        fs::write(at("var/cache/apt/archives/a.deb"), [0; 12]).unwrap();
        fs::create_dir_all(at("var/lib/snapd/snaps")).unwrap();
        fs::write(at("var/lib/snapd/snaps/core20_1974.snap"), [0; 7]).unwrap();
        fs::create_dir_all(at("var/log/journal/m")).unwrap();
        fs::write(at("var/log/journal/m/system.journal"), [1; 4096]).unwrap();
        fs::write(at("var/log/journal/m/system@0001.journal"), [1; 8192]).unwrap();
        let machine = Self { _temp: temp, root };
        machine.set("apt-get.out", SIMULATED);
        machine.set("apt-mark.out", "handmade\n");
        machine.set("uname.out", "6.8.0-45-generic\n");
        machine.set("snap.out", LISTED);
        machine
    }

    fn set(&self, name: &str, contents: &str) {
        fs::write(self.root.join(name), contents).unwrap();
    }

    fn lines(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.root.join(name))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn privileged(&self) -> Privileged<'_> {
        Privileged {
            kill: crate::process::end,
            root: &self.root,
            timeout: Duration::from_secs(30),
        }
    }

    /// Removes `items` in the order given, with `privileged`, collecting
    /// what the run told.
    fn run_with(
        &self,
        items: impl IntoIterator<Item = Item>,
        privileged: Privileged<'_>,
        cancelled: bool,
    ) -> (Outcome, Vec<Message>) {
        self.cancelling(items, privileged, cancelled, |_| false)
    }

    /// [`Self::run_with`], cancelling once `cancel_on` holds for a message.
    fn cancelling(
        &self,
        items: impl IntoIterator<Item = Item>,
        privileged: Privileged<'_>,
        cancelled: bool,
        cancel_on: impl Fn(&Message) -> bool,
    ) -> (Outcome, Vec<Message>) {
        let selection = Selection::new(items, &crate::sidebar::layout_tests::snapshot(0), |_| {
            None::<&PullRequest>
        });
        let tools = Tools {
            docker: Path::new("/nonexistent/ofa-test/docker").as_os_str(),
            environment: Environment::default(),
            system: privileged,
        };
        let mut messages = Vec::new();
        let flag = AtomicBool::new(cancelled);
        let outcome = remove_with(selection, tools, &flag, |message| {
            if cancel_on(&message) {
                flag.store(true, Ordering::Release);
            }
            messages.push(message);
        });
        (outcome, messages)
    }

    fn run(&self, items: impl IntoIterator<Item = Item>) -> (Outcome, Vec<Message>) {
        self.run_with(items, self.privileged(), false)
    }

    /// The bytes the archived journal file takes, which vacuuming frees.
    fn archived(&self) -> u64 {
        fs::metadata(self.root.join("var/log/journal/m/system@0001.journal"))
            .unwrap()
            .blocks()
            * 512
    }
}

fn stub(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    crate::test_executable::write(path, format!("#!/bin/sh\n{body}"), 0o700).unwrap();
}

fn package(name: &str) -> Entry {
    Entry::Package(Package {
        kernel: name.starts_with("linux-"),
        name: name.into(),
    })
}

fn snap(name: &str, revision: &str, size: Option<u64>) -> Entry {
    Entry::Snap(Snap {
        name: name.into(),
        revision: revision.into(),
        size,
    })
}

/// The items a report of `found` offers, in its order.
fn items(found: Vec<Entry>) -> Vec<Item> {
    Report {
        caches: Default::default(),
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: system::System {
            found,
            ..Default::default()
        },
        worktrees: Default::default(),
    }
    .items()
}

fn everything() -> Vec<Entry> {
    vec![
        Entry::AptCache(CacheSize::Exact(12)),
        package("libold1"),
        snap("core20", "1974", Some(7)),
        Entry::Journal(1 << 20),
    ]
}

fn key(item: &Item) -> String {
    match item.target() {
        Target::System(entry) => format!("{:?} {}", entry.kind(), entry.name())
            .trim_end()
            .to_owned(),
        other => format!("{other:?}"),
    }
}

fn done(outcome: &Outcome) -> Vec<String> {
    outcome.done.iter().map(key).collect()
}

/// Each skipped item with why.
fn skipped(outcome: &Outcome) -> Vec<(String, &Reason)> {
    outcome
        .skipped
        .iter()
        .map(|skipped| (key(&skipped.item), &skipped.reason))
        .collect()
}

/// The system error a reason carries.
fn system(reason: &Reason) -> Option<&SystemRemoveError> {
    match reason {
        Reason::Failed(RemoveError::System(error)) => Some(error),
        _ => None,
    }
}

#[test]
fn every_command_runs_through_pkexec_in_order_after_its_recheck() {
    let machine = Machine::new();
    let archived = machine.archived();
    let (outcome, messages) = machine.run(items(vec![
        Entry::AptCache(CacheSize::Exact(12)),
        package("libold1"),
        package("handmade"),
        package("libgone"),
        package("linux-image-6.8.0-45-generic"),
        snap("core20", "1974", Some(7)),
        snap("core22", "100", Some(9)),
        Entry::Journal(1 << 20),
    ]));

    assert_eq!(
        machine.lines("pkexec.log"),
        [
            "ofa-cleanup-batch --apt-clean --dpkg-start libold1 --dpkg-end --snap-remove core20 1974 --journal-vacuum",
        ]
    );
    // Neither its input nor its outputs are pipes that die with this app.
    assert!(
        machine.lines("pipes").is_empty(),
        "{:?}",
        machine.lines("pipes")
    );
    // pkexec sees nothing inherited: a fixed PATH, untranslated, no HOME, in `/`.
    assert!(
        machine
            .lines("pkexec.env")
            .iter()
            .all(|line| line == PATH_ENV)
    );
    assert_eq!(
        done(&outcome),
        [
            "AptCache",
            "AptPackage libold1",
            "SnapRevision core20 1974",
            "Journal"
        ]
    );
    let skipped = skipped(&outcome);
    assert!(matches!(
        skipped.as_slice(),
        [
            (_, Reason::Changed(Changed::Manual)),
            (_, Reason::Changed(Changed::NotAutoremovable)),
            (_, Reason::Changed(Changed::RunningKernel)),
            (_, Reason::Changed(Changed::SnapActive)),
        ]
    ));
    // Measured again: the cache, dpkg's Installed-Size, the snap file, the journal.
    assert_eq!(outcome.freed.bytes, 12 + 100 * 1024 + 7 + archived);
    assert!(!outcome.freed.exact());
    // Each group keeps what was measured, not what the scan guessed.
    let journal = outcome
        .by_group
        .iter()
        .find(|(group, _)| *group == FreedGroup::System(Part::Journal))
        .unwrap()
        .1;
    assert_eq!(journal.bytes, archived);
    assert!(journal.exact());
    assert!(
        !machine
            .root
            .join("var/lib/snapd/snaps/core20_1974.snap")
            .exists()
    );

    let commands: Vec<Option<String>> = messages
        .iter()
        .filter_map(|message| match message {
            Message::Running { command, .. } => Some(command.clone()),
            Message::Next { .. } => None,
        })
        .collect();
    assert_eq!(
        commands,
        [
            Some("pkexec ofa-cleanup-batch --apt-clean --dpkg-start libold1 --dpkg-end --snap-remove core20 1974 --journal-vacuum".to_owned()),
            None,
        ]
    );
    // The packages' recheck reran autoremove's simulation and showmanual.
    let ran = machine.lines("run.log");
    assert!(ran.contains(&format!("{APT_GET} --simulate autoremove")));
    assert!(ran.contains(&format!("{APT_MARK} showmanual")));
    assert!(ran.contains(&format!("{DPKG} -s -- libold1")));
}

#[test]
fn the_confirmations_count_is_at_most_one_batch_prompt() {
    let machine = Machine::new();
    let mut found = everything();
    found.insert(2, package("libold2"));
    let items = items(found);
    let expected = crate::cleanup::remove::prompts_for(&items, false);
    machine.run(items);
    assert_eq!(machine.lines("pkexec.log").len(), expected);
    assert_eq!(expected, 1);
}

#[test]
fn system_items_run_after_everything_in_process_in_their_groups_order() {
    let machine = Machine::new();
    let mut items = items(everything());
    items.reverse();
    let mut report = Report {
        caches: Default::default(),
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    };
    report.caches.found.push(fixtures::Cache {
        busy: false,
        kind: Kind::Cargo,
        outside_repo: false,
        path: machine.root.join("gone/target"),
        root: machine.root.join("gone"),
        size: CacheSize::Exact(1),
        walked: false,
    });
    items.extend(report.items());
    let (_, messages) = machine.run(items);
    let nexts: Vec<(usize, String)> = messages
        .iter()
        .filter_map(|message| match message {
            Message::Next { done, item, total } => {
                assert_eq!(*total, 5);
                Some((*done, key(item)))
            }
            Message::Running { .. } => None,
        })
        .collect();
    assert!(nexts[0].1.starts_with("Cache"), "{nexts:?}");
    let order: Vec<&str> = nexts[1..].iter().map(|(_, key)| key.as_str()).collect();
    assert_eq!(
        order,
        [
            "AptCache",
            "AptPackage libold1",
            "SnapRevision core20 1974",
            "Journal"
        ]
    );
    assert!(nexts.iter().enumerate().all(|(at, (done, _))| at == *done));
}

#[test]
fn a_refused_password_fails_the_batch_without_touching_anything() {
    let machine = Machine::new();
    machine.set("pkexec.exit", "126");
    let (outcome, _) = machine.run(items(everything()));
    assert_eq!(machine.lines("pkexec.log").len(), 1);
    assert!(outcome.done.is_empty());
    assert_eq!(outcome.skipped.len(), 4);
    assert!(
        skipped(&outcome)
            .iter()
            .all(|(_, reason)| matches!(reason, Reason::NotAuthorized))
    );
    assert_eq!(outcome.freed.bytes, 0);
    assert!(machine.root.join("var/cache/apt/archives/a.deb").exists());

    machine.set("pkexec.exit", "127");
    let (outcome, _) = machine.run(items(vec![package("libold1")]));
    assert!(matches!(
        skipped(&outcome).as_slice(),
        [(_, Reason::NotAuthorized)]
    ));
}

#[test]
fn a_held_dpkg_lock_reports_busy_and_changes_nothing() {
    let machine = Machine::new();
    machine.set("pkexec.exit", "2");
    machine.set(
        "pkexec.stderr",
        "dpkg: error: dpkg frontend lock was locked by another process with pid 4242\n",
    );
    let (outcome, _) = machine.run(items(vec![package("libold1"), package("libold2")]));
    assert_eq!(
        machine.lines("pkexec.log"),
        ["/usr/bin/dpkg --remove -- libold1 libold2"]
    );
    assert!(
        skipped(&outcome)
            .iter()
            .all(|(_, reason)| matches!(reason, Reason::PackageManagerBusy))
    );
    assert_eq!(outcome.skipped.len(), 2);
}

#[test]
fn each_package_goes_by_its_status_line_not_dpkgs_exit_code() {
    let machine = Machine::new();
    // dpkg removed the first and refused the second.
    machine.set("pkexec.exit", "1");
    machine.set("pkexec.partial", "");
    machine.set(
        "pkexec.stderr",
        "dpkg: dependency problems prevent removal of libold2:\n libnew depends on libold2.\n",
    );
    let (outcome, _) = machine.run(items(vec![package("libold1"), package("libold2")]));
    assert_eq!(done(&outcome), ["AptPackage libold1"]);
    assert!(matches!(
        skipped(&outcome).as_slice(),
        [(_, reason)] if matches!(
            system(reason),
            Some(SystemRemoveError::Failed { program: "dpkg", details })
                if details.contains("libnew depends on libold2")
        )
    ));
}

#[test]
fn a_package_dpkg_no_longer_knows_at_all_counts_as_removed() {
    let machine = Machine::new();
    machine.set("purge", "");
    let (outcome, _) = machine.run(items(vec![package("libold1")]));
    assert_eq!(done(&outcome), ["AptPackage libold1"]);
}

#[test]
fn a_package_still_installed_after_dpkg_succeeded_is_not_counted() {
    let machine = Machine::new();
    // pkexec succeeds yet plays no effect.
    stub(
        &machine.root.join(PKEXEC.trim_start_matches('/')),
        "exit 0\n",
    );
    let (outcome, _) = machine.run(items(vec![package("libold1")]));
    assert!(matches!(
        skipped(&outcome).as_slice(),
        [(_, reason)] if matches!(system(reason), Some(SystemRemoveError::StillInstalled))
    ));
}

#[test]
fn without_the_running_kernels_release_no_kernel_goes() {
    let machine = Machine::new();
    fs::remove_file(machine.root.join("uname.out")).unwrap();
    let (outcome, _) = machine.run(items(vec![
        package("libold1"),
        package("linux-image-6.8.0-40-generic"),
    ]));
    assert_eq!(
        machine.lines("pkexec.log"),
        ["/usr/bin/dpkg --remove -- libold1"]
    );
    assert!(matches!(
        skipped(&outcome).as_slice(),
        [(_, Reason::Changed(Changed::RunningKernel))]
    ));
}

#[test]
fn a_recheck_that_fails_lets_no_package_go() {
    let machine = Machine::new();
    fs::remove_file(machine.root.join("apt-mark.out")).unwrap();
    let (outcome, _) = machine.run(items(vec![package("libold1")]));
    assert!(machine.lines("pkexec.log").is_empty());
    assert!(matches!(
        skipped(&outcome).as_slice(),
        [(_, reason)] if matches!(system(reason), Some(SystemRemoveError::Check(_)))
    ));
}

#[test]
fn nothing_runs_once_cancelled() {
    let machine = Machine::new();
    let (outcome, _) = machine.run_with(items(everything()), machine.privileged(), true);
    assert!(machine.lines("pkexec.log").is_empty());
    assert!(machine.lines("run.log").is_empty());
    assert!(
        outcome
            .skipped
            .iter()
            .all(|skipped| matches!(skipped.reason, Reason::Cancelled))
    );
    assert_eq!(outcome.skipped.len(), 4);
}

fn refused_kill(_: &mut Child) -> std::io::Result<()> {
    Err(std::io::Error::from_raw_os_error(1)) // EPERM
}

#[test]
fn an_overdue_command_root_owns_is_waited_on_to_its_end() {
    let machine = Machine::new();
    machine.set("pkexec.sleep", "1");
    let privileged = Privileged {
        kill: refused_kill,
        timeout: Duration::from_millis(100),
        ..machine.privileged()
    };
    let (outcome, _) = machine.run_with(
        items(vec![Entry::AptCache(CacheSize::Exact(12))]),
        privileged,
        false,
    );
    // The kill was refused, so its real end counts: it succeeded.
    assert_eq!(done(&outcome), ["AptCache"]);
    assert_eq!(outcome.freed.bytes, 12);
}

#[test]
fn an_overdue_command_ended_at_its_password_prompt_is_not_authorized() {
    let machine = Machine::new();
    machine.set("pkexec.sleep", "20");
    let privileged = Privileged {
        timeout: Duration::from_millis(100),
        ..machine.privileged()
    };
    let start = Instant::now();
    let (outcome, _) = machine.run_with(
        items(vec![Entry::AptCache(CacheSize::Exact(12))]),
        privileged,
        false,
    );
    assert!(start.elapsed() < Duration::from_secs(15));
    assert!(matches!(
        skipped(&outcome).as_slice(),
        [(_, Reason::NotAuthorized)]
    ));
}

#[test]
fn a_snap_that_keeps_its_revisions_file_is_not_counted() {
    let machine = Machine::new();
    // pkexec succeeds yet plays no effect.
    stub(
        &machine.root.join(PKEXEC.trim_start_matches('/')),
        "exit 0\n",
    );
    let (outcome, _) = machine.run(items(vec![snap("core20", "1974", Some(7))]));
    assert!(outcome.done.is_empty());
    assert!(matches!(
        skipped(&outcome).as_slice(),
        [(_, reason)] if matches!(system(reason), Some(SystemRemoveError::StillInstalled))
    ));
}

#[test]
fn cancelling_before_the_batch_starts_skips_the_rest_without_a_prompt() {
    let machine = Machine::new();
    // Cancelled right as the batch command is named: never prompts or deletes.
    let (outcome, _) = machine.cancelling(
        items(everything()),
        machine.privileged(),
        false,
        |message| {
            matches!(
                message,
                Message::Running {
                    command: Some(_),
                    ..
                }
            )
        },
    );
    assert!(machine.lines("pkexec.log").is_empty());
    assert!(outcome.done.is_empty());
    assert_eq!(outcome.skipped.len(), 4);
    assert!(
        outcome
            .skipped
            .iter()
            .all(|skipped| matches!(skipped.reason, Reason::Cancelled))
    );
}

#[test]
fn a_cancel_seen_once_the_command_is_named_still_starts_nothing() {
    let machine = Machine::new();
    // The window's close lands just as the command is named: the flag is
    // checked after the name, so pkexec never runs.
    let (outcome, _) = machine.cancelling(
        items(vec![package("libold1")]),
        machine.privileged(),
        false,
        |message| {
            matches!(
                message,
                Message::Running {
                    command: Some(_),
                    ..
                }
            )
        },
    );
    assert!(machine.lines("pkexec.log").is_empty());
    assert!(matches!(
        skipped(&outcome).as_slice(),
        [(_, Reason::Cancelled)]
    ));
}

#[test]
fn a_package_gone_while_dpkg_never_ran_is_not_counted_as_freed() {
    let machine = Machine::new();
    // Someone else removes it while the password prompt is refused.
    stub(
        &machine.root.join(PKEXEC.trim_start_matches('/')),
        &format!(
            "touch '{}/removed/libold1'\nexit 126\n",
            machine.root.display()
        ),
    );
    let (outcome, _) = machine.run(items(vec![package("libold1")]));
    assert!(outcome.done.is_empty());
    assert_eq!(outcome.freed.bytes, 0);
    assert!(matches!(
        skipped(&outcome).as_slice(),
        [(_, Reason::NotAuthorized)]
    ));
    // dpkg -s ran only before, for the sizes; never again to count it.
    let states = machine.lines("run.log");
    assert_eq!(
        states.iter().filter(|line| line.starts_with(DPKG)).count(),
        1
    );
}

#[test]
fn installed_helper_runs_batch_via_helper_binary_with_one_call() {
    let machine = Machine::new();
    let helper = machine
        .root
        .join(crate::cleanup::polkit::HELPER_PATH.trim_start_matches('/'));
    fs::create_dir_all(helper.parent().unwrap()).unwrap();
    fs::write(&helper, crate::cleanup::polkit::helper_script()).unwrap();

    let (outcome, _) = machine.run(items(everything()));
    assert_eq!(
        machine.lines("pkexec.log"),
        [
            "ofa-cleanup-helper --apt-clean --dpkg-start libold1 --dpkg-end --snap-remove core20 1974 --journal-vacuum"
        ]
    );
    assert_eq!(
        done(&outcome),
        [
            "AptCache",
            "AptPackage libold1",
            "SnapRevision core20 1974",
            "Journal"
        ]
    );
}

#[test]
fn an_older_helper_is_reinstalled_with_the_narrower_rule() {
    let machine = Machine::new();
    let helper = machine
        .root
        .join(crate::cleanup::polkit::HELPER_PATH.trim_start_matches('/'));
    fs::create_dir_all(helper.parent().unwrap()).unwrap();
    fs::write(&helper, "#!/bin/sh\n# OFA-CLEANUP-HELPER-V2\n").unwrap();

    machine.run(items(everything()));
    // "Don't ask again" is off, yet the old rule must not survive: the
    // batch goes through the install script, not the old helper.
    let log = machine.lines("pkexec.log");
    assert_eq!(log.len(), 1);
    assert!(log[0].starts_with("ofa-cleanup-batch "), "{log:?}");
    assert!(log[0].contains("ofa-polkit-"), "{log:?}");
    assert!(
        log[0].ends_with(
            "--apt-clean --dpkg-start libold1 --dpkg-end --snap-remove core20 1974 --journal-vacuum"
        ),
        "{log:?}"
    );
}
