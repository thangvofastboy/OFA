//! Running a gate's external tool in a run's worktree: a child process on
//! the calling worker thread (never the UI thread), with a time limit, its
//! output kept to the last [`MAX_OUTPUT`] bytes of each stream, and an
//! environment of only what it needs. Values of the variables a company
//! names come from the user's environment and go nowhere but the child.
use super::{
    EnvError, Finding, GateKind, Outcome,
    report::{self, e2e_verdict, review_verdict},
    risk::risk,
    sanitize::clean,
};
use crate::{
    checkpoint,
    company::{E2eSetup, Gates, ReviewMode},
    policy::Grant,
};
use std::{
    ffi::OsString,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant, SystemTime},
};

/// The most bytes of each output stream kept.
pub(crate) const MAX_OUTPUT: usize = 256 * 1024;
/// The most bytes of output a timeline entry quotes.
const QUOTED_OUTPUT: usize = 2 * 1024;
/// How long a tool may run; both tools stop themselves at 15 minutes.
const RUN_LIMIT: Duration = Duration::from_secs(20 * 60);
/// How long a started application has to answer.
const READY_LIMIT: Duration = Duration::from_secs(120);
/// How long a Git query may take.
const GIT_LIMIT: Duration = Duration::from_secs(30);
/// How often a running child and a starting application are checked.
const POLL: Duration = Duration::from_millis(100);
/// Variables every tool gets from this process when set: where home and
/// temporary files are, and the locale.
const BASE_ENV: [&str; 16] = [
    "APPDATA",
    "HOME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "LOCALAPPDATA",
    "LOGNAME",
    "SHELL",
    "SYSTEMROOT",
    "TEMP",
    "TMP",
    "TMPDIR",
    "USER",
    "USERPROFILE",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
];
/// The refs a run's branch is compared against, first found first.
const BASE_REFS: [&str; 5] = [
    "origin/HEAD",
    "origin/main",
    "origin/master",
    "main",
    "master",
];

/// One gate run to carry out.
#[derive(Clone, Debug)]
pub(crate) struct Job {
    pub(crate) branch: String,
    pub(crate) kind: GateKind,
    /// Where review reports are written: the ledger's directory.
    pub(crate) output_dir: PathBuf,
    pub(crate) round: u32,
    pub(crate) run: String,
    pub(crate) settings: Gates,
    /// The run's checkout on this machine; `None` for a run elsewhere.
    pub(crate) worktree: Option<PathBuf>,
}

/// A child process to start: the tool, its arguments, and its environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    /// The program, as errors name it.
    pub(crate) tool: &'static str,
    pub(crate) args: Vec<OsString>,
    /// Variables set to fixed values.
    pub(crate) set: Vec<(&'static str, String)>,
    /// Variables passed through from the user's environment, by name.
    pub(crate) pass: Vec<String>,
}

/// The repository's own check command, run through the shell.
pub(crate) fn checks_line(command: &str) -> Line {
    let (tool, flag) = if cfg!(windows) {
        ("cmd", "/C")
    } else {
        ("sh", "-c")
    };
    Line {
        tool,
        args: vec![flag.into(), command.into()],
        set: vec![("CI", "1".to_owned())],
        pass: Vec::new(),
    }
}

/// A running sandbox container, removed when this drops. Killing the `docker`
/// client at a timeout or cancel leaves its container running, so the check
/// is only over once the container is gone.
struct Sandboxed(String);

impl Drop for Sandboxed {
    fn drop(&mut self) {
        // Best effort: the container has usually exited and removed itself.
        let _ = Command::new(program("docker"))
            .args(["rm", "-f", &self.0])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// The checkout's owner, which the sandbox runs as.
#[cfg(unix)]
fn owner(worktree: &Path) -> Option<(u32, u32)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(worktree).ok()?;
    Some((meta.uid(), meta.gid()))
}

#[cfg(not(unix))]
fn owner(_worktree: &Path) -> Option<(u32, u32)> {
    None
}

/// The line that runs a check: in the configured sandbox when there is one,
/// otherwise through the host's shell. A sandbox comes with the guard that
/// removes its container.
fn checks_in(command: &str, worktree: &Path) -> Result<(Line, Option<Sandboxed>), EnvError> {
    let Some(sandbox) = crate::devcontainer::current() else {
        return Ok((checks_line(command), None));
    };
    let path = worktree.to_str().ok_or(EnvError::NoWorktree)?;
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let name = format!("ofa-check-{}-{nanos}", std::process::id());
    let args = sandbox
        .run_args(path, command, &name, owner(worktree))
        .ok_or(EnvError::SandboxPath)?;
    let line = Line {
        tool: "docker",
        args: args.into_iter().map(OsString::from).collect(),
        set: Vec::new(),
        pass: Vec::new(),
    };
    Ok((line, Some(Sandboxed(name))))
}

/// Runs the check `command` in `worktree`. 0 passes, 126 (not executable)
/// and 127 (not found) mean the shell could not run it, which no fix can
/// repair, and any other code is a failure whose output goes to the fix task.
pub(crate) fn run_checks(
    line: &Line,
    command: &str,
    worktree: &Path,
    cancelled: &AtomicBool,
) -> Result<Outcome, EnvError> {
    let finished = match execute(line, worktree, RUN_LIMIT, cancelled) {
        Err(EnvError::Missing { tool: "sh" | "cmd" }) => return Err(EnvError::NoChecksCommand),
        other => other?,
    };
    // Docker's own failures (no daemon, no image) exit 125; the check never ran.
    if line.tool == "docker" && finished.code == Some(125) {
        return Err(EnvError::Exit {
            tool: "docker",
            code: 125,
            output: finished.quoted(),
        });
    }
    checks_verdict(command, &finished)
}

fn checks_verdict(command: &str, finished: &Finished) -> Result<Outcome, EnvError> {
    match finished.code {
        Some(0) => Ok(Outcome::Pass { flaky: 0 }),
        Some(code @ 126) => Err(EnvError::Exit {
            tool: "checks",
            code,
            output: finished.quoted(),
        }),
        Some(code) => Ok(Outcome::Fail(vec![Finding {
            title: format!("`{command}` exited with code {code}"),
            detail: finished.quoted(),
            ..Finding::default()
        }])),
        None => Err(EnvError::Signal { tool: "checks" }),
    }
}

/// The e2e run of round `round` against `app_url`.
pub(crate) fn e2e_line(round: u32, app_url: &str, setup: &E2eSetup) -> Line {
    let output = format!(".e2e/gate-{round}");
    Line {
        tool: "npx",
        args: [
            "e2e",
            "run",
            "--reporter",
            "junit",
            "--output",
            &output,
            "--max-failures",
            "5",
            "--max-duration",
            "900000",
        ]
        .into_iter()
        .map(OsString::from)
        .collect(),
        set: vec![
            ("E2E_TELEMETRY_DISABLED", "1".to_owned()),
            ("CI", "1".to_owned()),
            ("APP_URL", app_url.to_owned()),
        ],
        pass: setup.env.clone(),
    }
}

/// The review of `branch` against `base` in `worktree`, written to `output`.
pub(crate) fn review_line(
    worktree: &Path,
    base: &str,
    branch: &str,
    output: &Path,
    gates: &Gates,
) -> Line {
    let mut args: Vec<OsString> = vec!["review".into(), "--repo".into(), worktree.into()];
    for (flag, value) in [
        ("--from", base),
        ("--to", branch),
        ("--format", "json"),
        ("--audience", "agent"),
    ] {
        args.extend([flag.into(), value.into()]);
    }
    args.extend(["--output".into(), output.into()]);
    for (flag, value) in [("--max-tokens-budget", "400000"), ("--timeout", "15")] {
        args.extend([flag.into(), value.into()]);
    }
    Line {
        tool: "ocr",
        args,
        set: vec![("CI", "1".to_owned())],
        pass: gates.review_env.clone(),
    }
}

/// Where round `round`'s e2e report is.
pub(crate) fn e2e_report(worktree: &Path, round: u32) -> PathBuf {
    worktree
        .join(".e2e")
        .join(format!("gate-{round}"))
        .join("report.json")
}

/// Where round `round`'s review report of `run` goes in `dir`.
pub(crate) fn review_report(dir: &Path, run: &str, round: u32) -> PathBuf {
    let run: String = run
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(64)
        .collect();
    dir.join(format!("ocr-{run}-{round}.json"))
}

/// Runs `job` to its outcome, as `grant` allows. Blocks for as long as the
/// tool runs: call it on a worker thread.
pub(crate) fn run(grant: &Grant, job: &Job, cancelled: &AtomicBool) -> Outcome {
    match attempt(grant, job, cancelled) {
        Ok(outcome) => outcome,
        Err(error) => Outcome::EnvError(error),
    }
}

fn attempt(grant: &Grant, job: &Job, cancelled: &AtomicBool) -> Result<Outcome, EnvError> {
    grant.require(job.kind.intent())?;
    let worktree = job.worktree.as_deref().ok_or(EnvError::Remote)?;
    if !worktree.is_dir() {
        return Err(EnvError::NoWorktree);
    }
    // Coarse file times may round a fresh report's down.
    let since = SystemTime::now().checked_sub(Duration::from_secs(2));
    match job.kind {
        GateKind::Checks => {
            let command = job
                .settings
                .checks_command
                .as_deref()
                .filter(|command| !command.trim().is_empty())
                .ok_or(EnvError::NoChecksCommand)?;
            let (line, _container) = checks_in(command, worktree)?;
            // A risky command gets a checkpoint first, and does not run
            // without one.
            let Some(reason) = risk(command) else {
                return run_checks(&line, command, worktree, cancelled);
            };
            tracing::info!(%reason, "Taking a checkpoint before the check command");
            let id = checkpoint_before(worktree)
                .map_err(|error| EnvError::RestorePoint(Box::new(error)))?;
            Ok(keep_restore_point(
                run_checks(&line, command, worktree, cancelled)?,
                id.as_deref(),
            ))
        }
        GateKind::E2e => {
            let setup = &job.settings.e2e_setup;
            let (_server, app_url) = start_app(setup, worktree, cancelled)?;
            let finished = execute(
                &e2e_line(job.round, &app_url, setup),
                worktree,
                RUN_LIMIT,
                cancelled,
            )?;
            let path = e2e_report(worktree, job.round);
            let report = report::read(&path, since);
            Ok(e2e_verdict(finished.code, finished.quoted(), report, path))
        }
        GateKind::Review => {
            if job.settings.review_mode == ReviewMode::Delegate {
                return Err(EnvError::DelegateUnsupported);
            }
            let base = base_commit(worktree, cancelled)?;
            let _ = std::fs::create_dir_all(&job.output_dir);
            let path = review_report(&job.output_dir, &job.run, job.round);
            // A report a previous app session left must not pass for this one.
            let _ = std::fs::remove_file(&path);
            let line = review_line(worktree, &base, &job.branch, &path, &job.settings);
            let finished = execute(&line, worktree, RUN_LIMIT, cancelled)?;
            let report = report::read(&path, since);
            let threshold = job.settings.severity;
            Ok(review_verdict(
                finished.code,
                finished.quoted(),
                report,
                path,
                threshold,
            ))
        }
    }
}

/// Takes a checkpoint of `worktree`, as the checkpoints dialog and
/// `ofa checkpoint create` do. `None` when the latest checkpoint already holds
/// this state.
pub(super) fn checkpoint_before(worktree: &Path) -> crate::Result<Option<String>> {
    let checkout = checkpoint::local::checkout(worktree)?;
    checkpoint::direct::create(
        &checkout,
        "Before a risky check",
        checkpoint::direct::here,
    )
}

/// Adds the checkpoint to a failed check, so the fix task and the user can go
/// back to the state the check started from.
fn keep_restore_point(outcome: Outcome, id: Option<&str>) -> Outcome {
    match outcome {
        Outcome::Fail(mut findings) => {
            let saved = id.map_or_else(
                || "the latest checkpoint".to_owned(),
                |id| format!("checkpoint {id}"),
            );
            findings.push(Finding {
                title: "Checkpoint kept".to_owned(),
                detail: format!(
                    "The checkout's state from before the check is saved as {saved}. \
                     To go back: ofa checkpoint restore, or the Checkpoints dialog."
                ),
                ..Finding::default()
            });
            Outcome::Fail(findings)
        }
        other => other,
    }
}

/// Where the branch left its base: the merge base of `HEAD` and the first
/// of [`BASE_REFS`] the worktree knows.
fn base_commit(worktree: &Path, cancelled: &AtomicBool) -> Result<String, EnvError> {
    for reference in BASE_REFS {
        let line = Line {
            tool: "git",
            args: ["merge-base", "HEAD", reference]
                .into_iter()
                .map(OsString::from)
                .collect(),
            set: Vec::new(),
            pass: Vec::new(),
        };
        let finished = match execute(&line, worktree, GIT_LIMIT, cancelled) {
            Ok(finished) => finished,
            Err(EnvError::Cancelled) => return Err(EnvError::Cancelled),
            Err(_) => return Err(EnvError::NoBase),
        };
        let commit = String::from_utf8_lossy(&finished.stdout).trim().to_owned();
        if finished.code == Some(0)
            && commit.len() >= 40
            && commit.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Ok(commit);
        }
    }
    Err(EnvError::NoBase)
}

/// A child's exit and the ends of its output.
pub(super) struct Finished {
    pub(super) code: Option<i32>,
    pub(super) stdout: Vec<u8>,
    pub(super) stderr: Vec<u8>,
}

impl Finished {
    /// The end of what the tool printed, errors first, cleaned for quoting.
    pub(super) fn quoted(&self) -> String {
        let bytes = if self.stderr.iter().any(|b| !b.is_ascii_whitespace()) {
            &self.stderr
        } else {
            &self.stdout
        };
        let start = bytes.len().saturating_sub(QUOTED_OUTPUT);
        clean(&String::from_utf8_lossy(&bytes[start..]), QUOTED_OUTPUT)
    }
}

/// The program `tool` names on this platform.
fn program(tool: &str) -> OsString {
    #[cfg(windows)]
    if tool == "npx" {
        return "npx.cmd".into();
    }
    tool.into()
}

/// The environment a child starts with: `PATH` as the login shell sets it,
/// [`BASE_ENV`], the names `line` passes, and its fixed values.
fn environment(command: &mut Command, line: &Line) {
    command.env_clear();
    if let Some(path) = crate::login_env::path() {
        command.env("PATH", path);
    }
    for name in BASE_ENV {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    for name in &line.pass {
        if let Some(value) = crate::login_env::var(name) {
            command.env(name, value);
        }
    }
    for (name, value) in &line.set {
        command.env(name, value);
    }
}

/// Puts the child in a process group of its own, so stopping it stops
/// whatever it started.
fn own_group(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = command;
}

/// Stops `child` and its process group, then reaps it.
fn stop(child: &mut Child) {
    #[cfg(unix)]
    if let Some(group) = i32::try_from(child.id())
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    {
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// The last [`MAX_OUTPUT`] bytes `stream` yields, read on a thread of its own.
fn drain(stream: Option<impl Read + Send + 'static>) -> Option<thread::JoinHandle<Vec<u8>>> {
    let mut stream = stream?;
    thread::Builder::new()
        .name("herdr-gate-output".into())
        .spawn(move || {
            let mut kept = Vec::new();
            let mut buffer = [0; 8192];
            loop {
                match stream.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => {
                        kept.extend_from_slice(&buffer[..read]);
                        if kept.len() > 2 * MAX_OUTPUT {
                            kept.drain(..kept.len() - MAX_OUTPUT);
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            let start = kept.len().saturating_sub(MAX_OUTPUT);
            kept.split_off(start)
        })
        .ok()
}

/// Runs `line` in `cwd` until it exits, `limit` passes, or `cancelled` is
/// set. Blocks.
pub(super) fn execute(
    line: &Line,
    cwd: &Path,
    limit: Duration,
    cancelled: &AtomicBool,
) -> Result<Finished, EnvError> {
    let mut command = Command::new(program(line.tool));
    command
        .args(&line.args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    environment(&mut command, line);
    own_group(&mut command);
    let mut child = command.spawn().map_err(|source| match source.kind() {
        std::io::ErrorKind::NotFound => EnvError::Missing { tool: line.tool },
        _ => EnvError::Spawn {
            tool: line.tool,
            source,
        },
    })?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(source) => {
                stop(&mut child);
                return Err(EnvError::Spawn {
                    tool: line.tool,
                    source,
                });
            }
        }
        if cancelled.load(Ordering::Relaxed) {
            stop(&mut child);
            return Err(EnvError::Cancelled);
        }
        if started.elapsed() >= limit {
            stop(&mut child);
            return Err(EnvError::Timeout {
                tool: line.tool,
                minutes: limit.as_secs() / 60,
            });
        }
        thread::sleep(POLL);
    };
    // Whatever the tool left running would hold its output open.
    stop(&mut child);
    let finished = Finished {
        code: status.code(),
        stdout: stdout
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default(),
        stderr: stderr
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default(),
    };
    // A shell's "command not found".
    if finished.code == Some(127) {
        return Err(EnvError::Missing { tool: line.tool });
    }
    Ok(finished)
}

/// The application under test, started by `setup.start_command` when set
/// and stopped when the returned guard drops, with the address it answers.
fn start_app(
    setup: &E2eSetup,
    worktree: &Path,
    cancelled: &AtomicBool,
) -> Result<(Option<Server>, String), EnvError> {
    let Some(start) = setup.start_command.as_deref() else {
        let url = setup.app_url.clone().ok_or(EnvError::NoAppUrl)?;
        return Ok((None, url));
    };
    let ready = setup
        .ready_url
        .clone()
        .or_else(|| setup.app_url.clone())
        .ok_or(EnvError::NoAppUrl)?;
    let mut command = shell(start);
    command
        .current_dir(worktree)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    environment(
        &mut command,
        &Line {
            tool: "sh",
            args: Vec::new(),
            set: Vec::new(),
            pass: setup.env.clone(),
        },
    );
    own_group(&mut command);
    let child = command.spawn().map_err(|source| EnvError::Spawn {
        tool: "start_command",
        source,
    })?;
    let mut server = Server(child);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into();
    let started = Instant::now();
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err(EnvError::Cancelled);
        }
        if agent.get(&ready).call().is_ok() {
            break;
        }
        let exited = matches!(server.0.try_wait(), Ok(Some(_)));
        if exited || started.elapsed() >= READY_LIMIT {
            return Err(EnvError::NotReady {
                url: ready,
                seconds: READY_LIMIT.as_secs(),
            });
        }
        thread::sleep(POLL * 5);
    }
    let url = setup.app_url.clone().unwrap_or(ready);
    Ok((Some(server), url))
}

/// `text` run by the platform's shell.
fn shell(text: &str) -> Command {
    #[cfg(unix)]
    {
        let mut command = Command::new("sh");
        command.arg("-c").arg(text);
        command
    }
    #[cfg(windows)]
    {
        let mut command = Command::new("cmd");
        command.arg("/C").arg(text);
        command
    }
}

/// A started application, stopped with its process group when dropped.
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        stop(&mut self.0);
    }
}
