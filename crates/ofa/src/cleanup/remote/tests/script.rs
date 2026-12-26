//! The scan script itself, run by `/bin/sh` on this machine against a home
//! of its own, with fake `ps`, `du` and `uname` first on `PATH`: what it
//! offers, what it refuses and why, and that heartbeats keep a slow `du`
//! alive past the idle limit.
use super::*;
use herdr_client::{ScriptHost, ScriptLimits, run_script, shell_quote};
use parse_mod::{Parser, Why};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

/// Runs `script` on this machine, cancelled if it is still going after a
/// minute: heartbeats keep a stuck script past the idle limit, so the idle
/// limit alone does not bound a test.
fn run_bounded(script: &str, input: &[u8], raw: &mut Vec<u8>, idle: Duration) {
    let cancel = AtomicBool::new(false);
    let (finished, waiting) = mpsc::channel::<()>();
    let cancel_at = &cancel;
    thread::scope(|scope| {
        scope.spawn(move || {
            if waiting.recv_timeout(Duration::from_secs(60)) == Err(mpsc::RecvTimeoutError::Timeout)
            {
                cancel_at.store(true, Ordering::Relaxed);
            }
        });
        // Dropped on return or unwind, which wakes the watcher at once.
        let _finished = finished;
        let limits = ScriptLimits {
            output: 1024 * 1024,
            idle,
        };
        run_script(ScriptHost::Local, script, input, &mut *raw, limits, &cancel).unwrap();
    });
}

fn tool(bin: &Path, name: &str, body: &str) {
    let path = bin.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Runs the scan script as the host would, with `HOME` at `home`, the
/// tools in `bin` first, and `open` on stdin; the raw output and what it
/// parses to.
fn run(home: &Path, bin: &Path, open: &[&Path], idle: Duration) -> (Vec<u8>, parse_mod::Parsed) {
    let rows = table_mod::rows();
    let prefix = format!(
        "set -eu\nHOME={}\nexport HOME\nPATH={}:\"$PATH\"\nexport PATH\nunset XDG_CACHE_HOME CARGO_HOME GOCACHE PIP_CACHE_DIR GRADLE_USER_HOME npm_config_cache NPM_CONFIG_CACHE\n",
        shell_quote(&home.to_string_lossy()),
        shell_quote(&bin.to_string_lossy()),
    );
    let script = prefix + &script_mod::scan_body(&rows, 1);
    let input: String = open
        .iter()
        .map(|cwd| format!("O {}\n", cwd.display()))
        .collect();
    let mut raw = Vec::new();
    run_bounded(&script, input.as_bytes(), &mut raw, idle);
    let mut parser = Parser::new(&rows, 1024 * 1024);
    std::io::Write::write_all(&mut parser, &raw).unwrap();
    (raw, parser.finish().unwrap())
}

fn real(path: &Path) -> String {
    fs::canonicalize(path)
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

#[test]
fn the_script_offers_checked_caches_and_says_why_it_refuses_others() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let home = temp.path().join("home");
    let bin = temp.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    tool(
        &bin,
        "ps",
        r#"case "$*" in *comm=*) echo cargo; echo bash ;; *) echo "/usr/bin/cargo build"; echo bash ;; esac"#,
    );
    // Slow enough that only heartbeats keep the idle limit away.
    tool(
        &bin,
        "du",
        r#"case "$*" in *yarn) sleep 3 ;; esac; exec /usr/bin/du "$@""#,
    );
    let cargo_cache = home.join(".cargo/registry/cache");
    fs::create_dir_all(cargo_cache.join("index")).unwrap();
    fs::write(cargo_cache.join("index/crate"), vec![0u8; 8192]).unwrap();
    // A link where a cache should be is never followed.
    fs::create_dir_all(home.join("elsewhere")).unwrap();
    symlink(home.join("elsewhere"), home.join(".cargo/registry/src")).unwrap();
    // A pane inside a cache keeps it.
    let npm = home.join(".npm/_cacache");
    fs::create_dir_all(npm.join("sub")).unwrap();
    // pip's marker is there; uv's is not.
    fs::create_dir_all(home.join(".cache/pip/http")).unwrap();
    fs::create_dir_all(home.join(".cache/uv")).unwrap();
    // A pane at home blocks no cache below it.
    fs::create_dir_all(home.join(".cache/yarn")).unwrap();

    let (raw, parsed) = run(
        &home,
        &bin,
        &[&npm.join("sub"), &home],
        Duration::from_secs(2),
    );

    assert_eq!(parsed.uname, "Linux");
    assert!(parsed.free_kib.is_some());
    assert!(
        raw.windows(2).any(|w| w == b"H\0"),
        "heartbeats while du runs"
    );
    let offered: Vec<(&str, bool, &str)> = parsed
        .items
        .iter()
        .map(|item| match item {
            RemoteItem::DevCache {
                busy, path, row, ..
            } => (*row, *busy, path.as_str()),
            other => panic!("{other:?}"),
        })
        .collect();
    let (cargo_path, pip_path, yarn_path) = (
        real(&cargo_cache),
        real(&home.join(".cache/pip")),
        real(&home.join(".cache/yarn")),
    );
    assert_eq!(
        offered,
        vec![
            ("cargo registry cache", true, cargo_path.as_str()),
            ("yarn", false, yarn_path.as_str()),
            ("pip", false, pip_path.as_str()),
        ]
    );
    let meta = fs::metadata(&cargo_cache).unwrap();
    assert!(matches!(
        &parsed.items[0],
        RemoteItem::DevCache { file, kib, .. }
            if file.dev == meta.dev() && file.ino == meta.ino() && *kib >= 8
    ));
    assert_eq!(
        parsed.refused,
        vec![
            ("cargo registry sources", Why::Symlink),
            ("npm", Why::Open),
            ("uv", Why::Marker),
        ]
    );
}

#[test]
fn the_script_stops_after_saying_a_system_that_is_not_linux() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let home = temp.path().join("home");
    let bin = temp.path().join("bin");
    fs::create_dir_all(home.join(".cache/yarn")).unwrap();
    fs::create_dir_all(&bin).unwrap();
    tool(&bin, "uname", "echo Darwin");
    let (_, parsed) = run(&home, &bin, &[], Duration::from_secs(5));
    assert_eq!(parsed.uname, "Darwin");
    assert!(parsed.items.is_empty() && parsed.refused.is_empty() && parsed.free_kib.is_none());
}

#[test]
fn a_cache_that_is_home_or_holds_it_is_refused() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let home = temp.path().join("home");
    let bin = temp.path().join("bin");
    fs::create_dir_all(home.join("http")).unwrap();
    fs::create_dir_all(&bin).unwrap();
    // PIP_CACHE_DIR naming the home folder itself.
    let rows = table_mod::rows();
    let script = format!(
        "set -eu\nunset XDG_CACHE_HOME CARGO_HOME GOCACHE GRADLE_USER_HOME npm_config_cache NPM_CONFIG_CACHE\nHOME={home}\nPIP_CACHE_DIR={home}\nexport HOME PIP_CACHE_DIR\n{}",
        script_mod::scan_body(&rows, 1),
        home = shell_quote(&home.to_string_lossy()),
    );
    let mut raw = Vec::new();
    run_bounded(&script, &[], &mut raw, Duration::from_secs(10));
    let mut parser = Parser::new(&rows, 1024 * 1024);
    std::io::Write::write_all(&mut parser, &raw).unwrap();
    let parsed = parser.finish().unwrap();
    assert!(parsed.items.is_empty());
    assert_eq!(parsed.refused, vec![("pip", Why::Home)]);
}

#[test]
fn a_cache_reached_through_a_linked_folder_is_refused() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let home = temp.path().join("home");
    let bin = temp.path().join("bin");
    fs::create_dir_all(home.join("moved/cache")).unwrap();
    fs::create_dir_all(home.join(".cargo")).unwrap();
    fs::create_dir_all(&bin).unwrap();
    // The cache folder itself is real; the folder above it is a link.
    symlink(home.join("moved"), home.join(".cargo/registry")).unwrap();
    tool(&bin, "uname", "echo Linux");
    tool(&bin, "ps", "echo bash");
    let (_, parsed) = run(&home, &bin, &[], Duration::from_secs(10));
    assert!(parsed.items.is_empty());
    assert_eq!(parsed.refused, vec![("cargo registry cache", Why::Symlink)]);
}

#[test]
fn a_scan_stuck_in_a_slow_command_is_stopped_at_its_deadline() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let home = temp.path().join("home");
    let bin = temp.path().join("bin");
    let pid_file = temp.path().join("du.pid");
    fs::create_dir_all(home.join(".cache/yarn")).unwrap();
    fs::create_dir_all(&bin).unwrap();
    tool(&bin, "uname", "echo Linux");
    tool(&bin, "ps", "echo bash");
    // Heartbeats keep this `du` within the idle limit: only the deadline ends it.
    tool(
        &bin,
        "du",
        &format!(
            "echo $$ > {}\nexec sleep 30",
            shell_quote(&pid_file.to_string_lossy())
        ),
    );
    let prefix = format!(
        "set -eu\nHOME={}\nexport HOME\nPATH={}:\"$PATH\"\nexport PATH\nunset XDG_CACHE_HOME CARGO_HOME GOCACHE PIP_CACHE_DIR GRADLE_USER_HOME npm_config_cache NPM_CONFIG_CACHE\n",
        shell_quote(&home.to_string_lossy()),
        shell_quote(&bin.to_string_lossy()),
    );
    let (sent, received) = mpsc::channel();
    thread::spawn(move || {
        let mut runner = |body: &str,
                          input: &[u8],
                          sink: &mut (dyn std::io::Write + Send),
                          limits: ScriptLimits,
                          stop: &AtomicBool| {
            let script = format!("{prefix}{body}");
            run_script(ScriptHost::Local, &script, input, sink, limits, stop)
        };
        let started = std::time::Instant::now();
        let result = scan_mod::scan_with(
            &mut runner,
            &[] as &[&str],
            Duration::from_secs(3),
            &AtomicBool::new(false),
        );
        let _ = sent.send((result, started.elapsed()));
    });
    let Ok((result, took)) = received.recv_timeout(Duration::from_secs(30)) else {
        panic!("the scan was not stopped at its deadline");
    };
    assert!(matches!(result, Err(Error::TimedOut)), "{result:?}");
    assert!(took < Duration::from_secs(10), "stopped after {took:?}");
    let pid = fs::read_to_string(&pid_file).unwrap();
    let proc_dir = Path::new("/proc").join(pid.trim());
    let gone = (0..50).any(|_| {
        thread::sleep(Duration::from_millis(100));
        !proc_dir.exists()
    });
    assert!(gone, "the slow command outlived the scan");
}

/// Over SSH a dropped connection kills no process group on the host: the
/// next heartbeat finding its reader gone is what stops the slow command.
#[test]
fn a_heartbeat_with_no_reader_left_kills_the_slow_command() {
    hang_up_during_du(false);
}

/// A shell started with `SIGPIPE` ignored cannot trap it, so the failed
/// heartbeat write is what stops the command there.
#[test]
fn a_heartbeat_with_no_reader_left_kills_the_slow_command_with_sigpipe_ignored() {
    hang_up_during_du(true);
}

fn hang_up_during_du(ignore_sigpipe: bool) {
    use std::{
        io::Read,
        process::{Command, Stdio},
    };
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let home = temp.path().join("home");
    let bin = temp.path().join("bin");
    let pid_file = temp.path().join("du.pid");
    fs::create_dir_all(home.join(".cache/yarn")).unwrap();
    fs::create_dir_all(&bin).unwrap();
    tool(&bin, "uname", "echo Linux");
    tool(&bin, "ps", "echo bash");
    tool(
        &bin,
        "du",
        &format!(
            "echo $$ > {}\nexec sleep 30",
            shell_quote(&pid_file.to_string_lossy())
        ),
    );
    let script = format!(
        "set -eu\nHOME={}\nexport HOME\nPATH={}:\"$PATH\"\nexport PATH\nunset XDG_CACHE_HOME CARGO_HOME GOCACHE PIP_CACHE_DIR GRADLE_USER_HOME npm_config_cache NPM_CONFIG_CACHE\n{}",
        shell_quote(&home.to_string_lossy()),
        shell_quote(&bin.to_string_lossy()),
        script_mod::scan_body(&table_mod::rows(), 1),
    );
    let mut command = Command::new("/bin/sh");
    if ignore_sigpipe {
        command.args(["-c", "trap '' PIPE; exec /bin/sh -c \"$0\""]);
    } else {
        command.arg("-c");
    }
    let mut child = command
        .arg(&script)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    // Read until a heartbeat while `du` runs, then hang up the way a
    // dropped connection would.
    let mut seen = Vec::new();
    let mut byte = [0u8; 1];
    while !(seen.ends_with(b"\0H\0") && pid_file.exists()) && seen.len() < 64 * 1024 {
        if stdout.read(&mut byte).unwrap() == 0 {
            break;
        }
        seen.push(byte[0]);
    }
    drop(stdout);
    let pid = fs::read_to_string(&pid_file).unwrap_or_default();
    let proc_dir = Path::new("/proc").join(pid.trim());
    let gone = !pid.trim().is_empty()
        && (0..80).any(|_| {
            thread::sleep(Duration::from_millis(100));
            !proc_dir.exists()
        });
    let exited = (0..50).any(|_| {
        thread::sleep(Duration::from_millis(100));
        child.try_wait().unwrap().is_some()
    });
    if !exited {
        let _ = child.kill();
        let _ = child.wait();
    }
    assert!(seen.ends_with(b"\0H\0"), "no heartbeat while du ran");
    assert!(gone, "the slow command outlived its reader");
    assert!(exited, "the script outlived its reader");
}

/// BusyBox `ps` has no `-e`; a `ps` that prints nothing cannot be trusted
/// either. Both leave every row busy and say why once.
#[test]
fn a_ps_that_fails_or_lists_nothing_makes_every_row_busy_and_says_so() {
    for ps in [
        "echo 'ps: invalid option -- e' >&2; exit 1",
        ":",
        r#"case "$*" in *comm=*) ;; *) echo bash ;; esac"#,
        r#"case "$*" in *comm=*) echo bash ;; *) exit 1 ;; esac"#,
    ] {
        let temp = crate::test_tempdir::private_tempdir().unwrap();
        let home = temp.path().join("home");
        let bin = temp.path().join("bin");
        fs::create_dir_all(home.join(".cache/yarn")).unwrap();
        fs::create_dir_all(&bin).unwrap();
        tool(&bin, "uname", "echo Linux");
        tool(&bin, "ps", ps);
        let (raw, parsed) = run(&home, &bin, &[], Duration::from_secs(10));
        assert!(parsed.ps_unsupported, "{ps}");
        assert_eq!(raw.windows(5).filter(|w| w == b"W\0ps\0").count(), 1);
        assert!(matches!(
            parsed.items.as_slice(),
            [RemoteItem::DevCache {
                row: "yarn",
                busy: true,
                ..
            }]
        ));
    }
}
