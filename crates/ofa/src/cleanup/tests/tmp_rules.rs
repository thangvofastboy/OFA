use super::*;
use crate::cleanup::home::{Dirs, Limits, OLD, TempRules, scan_in, temp_entry};
use std::{
    ffi::OsString,
    fs::FileTimes,
    os::unix::{fs::MetadataExt, fs::symlink, net::UnixListener},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// A private temp directory standing in for `/tmp`.
fn tmp() -> (tempfile::TempDir, PathBuf) {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let tmp = temp.path().canonicalize().unwrap().join("tmp");
    fs::create_dir(&tmp).unwrap();
    (temp, tmp)
}

fn rules(tmp: &Path, now: SystemTime) -> TempRules {
    let cutoff = now
        .checked_sub(OLD)
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap();
    TempRules {
        cutoff: i64::try_from(cutoff.as_secs()).unwrap(),
        device: fs::metadata(tmp).unwrap().dev(),
        owner: rustix::process::geteuid().as_raw(),
    }
}

fn limits(entries: usize) -> Limits {
    Limits {
        deadline: Instant::now() + Duration::from_secs(60),
        entries,
    }
}

fn offered(path: &Path, rules: &TempRules) -> Option<CacheSize> {
    temp_entry(path, rules, limits(1000), &|| false)
}

fn set_modified(path: &Path, time: SystemTime) {
    fs::File::open(path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(time))
        .unwrap();
}

#[test]
fn an_old_tree_of_the_users_is_offered_with_its_size() {
    let (_temp, tmp) = tmp();
    touch(&tmp, "old/a/b.txt");
    touch(&tmp, "old.log");
    let later = SystemTime::now() + 8 * DAY;
    let size = offered(&tmp.join("old"), &rules(&tmp, later)).unwrap();
    assert!(
        matches!(size, CacheSize::Exact(bytes) if bytes > 0),
        "{size:?}"
    );
    // A plain file at the top is an entry too.
    assert!(offered(&tmp.join("old.log"), &rules(&tmp, later)).is_some());
}

#[test]
fn a_file_changed_within_seven_days_keeps_its_whole_tree() {
    let (_temp, tmp) = tmp();
    touch(&tmp, "tree/deep/down/fresh.txt");
    touch(&tmp, "tree/stale.txt");
    let real = SystemTime::now();
    set_modified(&tmp.join("tree/deep/down/fresh.txt"), real + 2 * DAY);
    assert!(offered(&tmp.join("tree"), &rules(&tmp, real + 8 * DAY)).is_none());
}

#[test]
fn the_status_change_time_counts_as_well_as_the_modification_time() {
    let (_temp, tmp) = tmp();
    touch(&tmp, "unpacked/dir/file.txt");
    // Old modification times, as an unpacked archive keeps them; the
    // status change time is now and cannot be set back.
    let real = SystemTime::now();
    for path in ["unpacked/dir/file.txt", "unpacked/dir", "unpacked"] {
        set_modified(&tmp.join(path), real - 30 * DAY);
    }
    assert!(offered(&tmp.join("unpacked"), &rules(&tmp, real + 3 * DAY)).is_none());
    assert!(offered(&tmp.join("unpacked"), &rules(&tmp, real + 8 * DAY)).is_some());
}

#[test]
fn a_socket_or_a_fifo_keeps_its_tree() {
    let (_temp, tmp) = tmp();
    fs::create_dir_all(tmp.join("tmux-1000")).unwrap();
    let _listener = UnixListener::bind(tmp.join("tmux-1000/default")).unwrap();
    fs::create_dir_all(tmp.join("pipes")).unwrap();
    rustix::fs::mknodat(
        rustix::fs::CWD,
        tmp.join("pipes/fifo"),
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
    let later = rules(&tmp, SystemTime::now() + 8 * DAY);
    assert!(offered(&tmp.join("tmux-1000"), &later).is_none());
    assert!(offered(&tmp.join("pipes"), &later).is_none());
    // A socket right at the top is not an entry either.
    let _top = UnixListener::bind(tmp.join("agent.sock")).unwrap();
    assert!(offered(&tmp.join("agent.sock"), &later).is_none());
}

#[test]
fn a_walk_cut_short_by_its_budget_counts_as_not_old() {
    let (_temp, tmp) = tmp();
    for index in 0..5 {
        touch(&tmp, &format!("many/{index}"));
    }
    let later = rules(&tmp, SystemTime::now() + 8 * DAY);
    let many = tmp.join("many");
    assert!(temp_entry(&many, &later, limits(3), &|| false).is_none());
    assert!(temp_entry(&many, &later, limits(100), &|| false).is_some());
    assert!(temp_entry(&many, &later, limits(100), &|| true).is_none());
}

#[test]
fn a_link_another_users_entry_or_one_on_another_device_is_never_offered() {
    let (_temp, tmp) = tmp();
    touch(&tmp, "mine/a");
    symlink(tmp.join("mine"), tmp.join("link")).unwrap();
    let later = rules(&tmp, SystemTime::now() + 8 * DAY);
    assert!(offered(&tmp.join("mine"), &later).is_some());
    assert!(offered(&tmp.join("link"), &later).is_none());
    let theirs = TempRules {
        owner: later.owner ^ 1,
        ..later
    };
    assert!(offered(&tmp.join("mine"), &theirs).is_none());
    // Such as the AppImage's own `.mount_*` or an sshfs mount.
    let mounted = TempRules {
        device: later.device ^ 1,
        ..later
    };
    assert!(offered(&tmp.join("mine"), &mounted).is_none());
}

/// The home groups under a fake home `home` and temp folder `tmp`, as
/// seen at `now`, with `proc` as `/proc`.
fn scan_tmp(home: &Path, tmp: &Path, proc: &Path, now: SystemTime) -> crate::cleanup::home::Home {
    let pairs = [("HOME", home.as_os_str().to_owned())];
    let mut dirs = Dirs::from_env(|name: &str| {
        pairs
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, value): &(&str, OsString)| value.clone())
    })
    .unwrap();
    dirs.proc = proc.to_path_buf();
    dirs.tmp = tmp.to_path_buf();
    // Never there, so the real `/var/tmp` is not read.
    dirs.var_tmp = proc.join("var_tmp");
    dirs.xauthority = Some(tmp.join("xauth_abc"));
    scan_in(
        &dirs,
        now,
        Instant::now() + Duration::from_secs(60),
        &|| false,
        &mut |_, _| {},
    )
}

fn temps(home: &crate::cleanup::home::Home) -> Vec<&crate::cleanup::home::Entry> {
    home.found
        .iter()
        .filter(|entry| entry.kind == ItemKind::TempEntry)
        .collect()
}

#[test]
fn the_scan_offers_old_temp_entries_unticked_but_never_the_display_key_or_a_working_folder() {
    let (temp, tmp) = tmp();
    let home = temp.path().join("home");
    fs::create_dir(&home).unwrap();
    touch(&tmp, "old/a.txt");
    touch(&tmp, "xauth_abc");
    touch(&tmp, "build/out/a.o");
    // A shell still working in `build/out`.
    let proc = temp.path().join("proc");
    let shell = proc.join("7");
    fs::create_dir_all(&shell).unwrap();
    fs::write(shell.join("stat"), "7 (bash) S 1\n").unwrap();
    fs::write(shell.join("comm"), "bash\n").unwrap();
    fs::write(shell.join("cmdline"), "bash\0").unwrap();
    symlink(tmp.join("build/out"), shell.join("cwd")).unwrap();
    let found = scan_tmp(&home, &tmp, &proc, SystemTime::now() + 8 * DAY);
    let temps = temps(&found);
    assert_eq!(temps.len(), 1, "{temps:?}");
    let old = temps[0];
    assert_eq!(old.path, tmp.join("old"));
    assert_eq!(old.name, tmp.join("old").to_string_lossy());
    assert_eq!(old.root, tmp);
    assert!(!old.ticked);
    assert_eq!(old.scope, crate::cleanup::home::Scope::Temp);
    // Nothing is a week old yet.
    let now = scan_tmp(&home, &tmp, &proc, SystemTime::now());
    assert!(self::temps(&now).is_empty());
}

#[test]
fn a_temp_folder_holding_the_home_folder_is_not_scanned() {
    let (temp, tmp) = tmp();
    // A sandbox whose home folder sits in the temp folder.
    let home = tmp.join("home");
    touch(&home, "notes.txt");
    touch(&tmp, "old/a.txt");
    let found = scan_tmp(
        &home,
        &tmp,
        &temp.path().join("proc"),
        SystemTime::now() + 8 * DAY,
    );
    assert!(temps(&found).is_empty());
    assert!(found.failed.iter().any(|error| matches!(
        error,
        crate::cleanup::home::Error::RootHoldsHome { root } if *root == tmp
    )));
}
