//! The caller's side: build a request from the command line, send it to
//! the running app (or read the app's files), and print the answer as text
//! or, with `--json`, as one JSON document.
mod app;
#[cfg(target_os = "linux")]
pub(crate) use app::hand_over;
mod browser;
mod claude;
mod cleanup;
mod events;
mod favorite;
mod help;
mod hosts;
mod local;
mod security;
mod settings;
mod tabs;
mod tasks;
mod work;

use super::{
    ErrorCode,
    protocol::{Call, Caller, Request, Response, relay::Via},
};
#[cfg(unix)]
use super::{socket, socket_path};
use crate::cli::control::{
    BrowserCommand, ControlCommand, GateCommand, Invocation, McpCommand, ReviewCommand,
};
use serde::Serialize;
use std::{
    io::{IsTerminal as _, Write as _},
    process::ExitCode,
};

/// Exit statuses, the same for every command. 0 is done.
pub(crate) mod exit {
    /// Refused or failed.
    pub const REFUSED: u8 = 1;
    /// Invalid arguments, or an address or file that cannot be shown.
    pub const USAGE: u8 = 2;
    /// No OFA is listening, so a caller can fall back to printing.
    pub const NOT_RUNNING: u8 = 3;
    /// Nothing yet: no notes, no event, or the condition waited for.
    pub const NOTHING: u8 = 4;
    /// The window, workspace, tab, host, or file named is not there.
    pub const NOT_FOUND: u8 = 5;
    /// A dialog holds the window, or the app is busy with other requests.
    pub const BUSY: u8 = 6;
    /// The app did not answer in time.
    pub const TIMEOUT: u8 = 7;
    /// This platform or this version of the app cannot do it.
    pub const UNSUPPORTED: u8 = 8;
}

/// What a command printed, and how it exits.
pub(crate) struct Output {
    text: String,
    json: serde_json::Value,
    status: u8,
    /// Output whose bytes matter, such as a patch: written unchanged into a
    /// pipe or file, and shown from `text` on a terminal.
    bytes: Option<Vec<u8>>,
}

impl Output {
    /// A message for a person; JSON carries it as `{"message": ...}`.
    pub(crate) fn message(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            json: serde_json::json!({ "message": text }),
            text,
            status: 0,
            bytes: None,
        }
    }

    /// `text` for a person, `data` for a program.
    pub(crate) fn data(text: impl Into<String>, data: &impl Serialize) -> crate::Result<Self> {
        Ok(Self {
            text: text.into(),
            json: serde_json::to_value(data)?,
            status: 0,
            bytes: None,
        })
    }

    /// `bytes` exactly, for a program reading a pipe; `data` for `--json`.
    pub(crate) fn bytes(bytes: Vec<u8>, data: &impl Serialize) -> crate::Result<Self> {
        Ok(Self {
            text: String::from_utf8_lossy(&bytes).trim_end().to_owned(),
            json: serde_json::to_value(data)?,
            status: 0,
            bytes: Some(bytes),
        })
    }

    /// Done, but with nothing to report: exits [`exit::NOTHING`].
    pub(crate) fn nothing(mut self) -> Self {
        self.status = exit::NOTHING;
        self
    }

    /// The text for a person and the data for a program, as `ofa mcp`
    /// answers a tool call with both.
    pub(crate) fn parts(&self) -> (&str, &serde_json::Value) {
        (&self.text, &self.json)
    }
}

/// Reads one variable of the caller's environment; tests inject their own.
pub(crate) type EnvReader =
    std::sync::Arc<dyn Fn(&str) -> Option<std::ffi::OsString> + Send + Sync>;

/// Whose pane, workspace and daemon a request names.
#[derive(Clone)]
pub(crate) enum CallerSource {
    /// The variables Herdr set in the caller's environment.
    Env(EnvReader),
    /// Exactly this caller, whatever this process's environment holds: a
    /// command relayed from a paired device, which has no pane here.
    Explicit(Caller),
}

/// Who asks and where: the caller, the folder commands that work in a
/// checkout default to, and the window `--window` names.
#[derive(Clone)]
pub(crate) struct Context {
    /// The current directory for the command line; for a relay, the open
    /// checkout its `--repo` names, or none.
    pub base_dir: Option<std::path::PathBuf>,
    pub caller: CallerSource,
    pub json: bool,
    pub window: Option<u64>,
}

impl Context {
    /// The command line's and MCP's: this process's environment and folder.
    pub(crate) fn new(json: bool, window: Option<u64>) -> Self {
        Self {
            base_dir: std::env::current_dir().ok(),
            caller: CallerSource::Env(std::sync::Arc::new(|name: &str| std::env::var_os(name))),
            json,
            window,
        }
    }

    /// A command relayed from a paired device: no pane, no workspace, no
    /// daemon of its own, and only the checkout `repo` names to work in.
    pub(crate) fn for_relay(repo: Option<std::path::PathBuf>) -> Self {
        Self {
            base_dir: repo,
            caller: CallerSource::Explicit(Caller::default()),
            json: true,
            window: None,
        }
    }

    /// True when this command was relayed from a paired device rather than
    /// run locally on the computer.
    pub(crate) fn is_relayed(&self) -> bool {
        matches!(self.caller, CallerSource::Explicit(_))
    }

    /// A variable of the caller's environment, when set and not empty; a
    /// relayed caller has none.
    pub(crate) fn env(&self, name: &str) -> Option<String> {
        match &self.caller {
            CallerSource::Env(read) => read(name)
                .and_then(|value| value.into_string().ok())
                .filter(|value| !value.is_empty()),
            CallerSource::Explicit(_) => None,
        }
    }

    /// The folder a command works in when it names none.
    pub(crate) fn base_dir(&self) -> std::io::Result<std::path::PathBuf> {
        self.base_dir.clone().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no folder to work in: name a checkout with --repo",
            )
        })
    }

    pub(crate) fn caller(&self) -> crate::Result<Caller> {
        self.caller_in(None)
    }

    /// The caller, in `workspace` when it names one.
    pub(crate) fn caller_in(&self, workspace: Option<String>) -> crate::Result<Caller> {
        match &self.caller {
            CallerSource::Env(read) => Ok(Caller {
                pane_id: self.env("HERDR_PANE_ID"),
                workspace_id: workspace.or_else(|| self.env("HERDR_WORKSPACE_ID")),
                // Any value counts, so a socket that is not UTF-8 is an error
                // below rather than a caller routed by pane alone.
                daemon_socket: match read("HERDR_SOCKET_PATH") {
                    Some(_) => Some(notes_daemon()?),
                    None => None,
                },
                window: self.window,
                via: None,
            }),
            CallerSource::Explicit(caller) => Ok(Caller {
                workspace_id: workspace.or_else(|| caller.workspace_id.clone()),
                window: self.window.or(caller.window),
                ..caller.clone()
            }),
        }
    }

    /// Sends `op` of a family and returns the app's answer, an error answer
    /// already turned into an error.
    pub(crate) fn call<T>(
        &self,
        family: impl FnOnce(Call<T>) -> Request,
        op: T,
    ) -> crate::Result<Response> {
        self.call_in(None, family, op)
    }

    /// [`Self::call`], as a caller in `workspace` when it names one.
    pub(crate) fn call_in<T>(
        &self,
        workspace: Option<String>,
        family: impl FnOnce(Call<T>) -> Request,
        op: T,
    ) -> crate::Result<Response> {
        let request = family(Call {
            caller: self.caller_in(workspace)?,
            op,
        });
        match send(&request)? {
            Response::Error { code, message } => {
                Err(crate::Error::ControlRejected { code, message })
            }
            response => Ok(response),
        }
    }

    /// For operations whose answer is only `Done`.
    pub(crate) fn act<T>(
        &self,
        family: impl FnOnce(Call<T>) -> Request,
        op: T,
    ) -> crate::Result<Output> {
        match self.call(family, op)? {
            Response::Done { message } => Ok(Output::message(message)),
            response => Err(unexpected(response)),
        }
    }
}

/// Notes must never fall back to pane-only routing, even in the default session.
fn notes_daemon() -> crate::Result<String> {
    daemon_string(herdr_client::ConnectTarget::Local.socket_path()?)
}

/// The socket as the protocol carries it. A path that is not UTF-8 is an
/// error, not a caller who names no daemon: that would route by pane alone.
fn daemon_string(path: std::path::PathBuf) -> crate::Result<String> {
    path.into_os_string()
        .into_string()
        .map_err(|path| crate::Error::ControlDaemonSocketEncoding { path: path.into() })
}

thread_local! {
    /// The relay every request this thread sends carries; see [`relay_as`].
    static RELAY: std::cell::RefCell<Option<Via>> = const { std::cell::RefCell::new(None) };
}

/// Marks every request this thread sends from now on as relayed by `via`,
/// or as direct with `None`. `ofa mcp` runs its tools on one thread and sets
/// this once it knows its client, so no request it sends, whichever command
/// builds it, reaches the app unmarked.
pub(crate) fn relay_as(via: Option<Via>) {
    RELAY.with(|relay| *relay.borrow_mut() = via);
}

/// The relay this thread's requests carry now.
#[cfg(test)]
pub(crate) fn relay() -> Option<Via> {
    RELAY.with(|relay| relay.borrow().clone())
}

#[cfg(unix)]
fn send(request: &Request) -> crate::Result<Response> {
    let path = socket_path().ok_or(crate::Error::MissingStateRoot)?;
    let Some(via) = RELAY.with(|relay| relay.borrow().clone()) else {
        return socket::call(&path, request);
    };
    let mut relayed = request.clone();
    relayed.set_via(Some(via));
    socket::call(&path, &relayed)
}

#[cfg(not(unix))]
fn send(_: &Request) -> crate::Result<Response> {
    Err(crate::Error::ControlUnsupported)
}

fn rejected(response: Response) -> crate::Error {
    match response {
        Response::Error { code, message } => crate::Error::ControlRejected { code, message },
        response => unexpected(response),
    }
}

/// An answer of another kind than asked for: an app of another version.
pub(crate) fn unexpected(response: Response) -> crate::Error {
    tracing::debug!(?response, "Unexpected control response");
    crate::Error::ControlNoResponse
}

/// Sends the user's notes to the agent in this process's Herdr pane, through
/// the running OFA. Blocking: call it off the UI thread.
#[cfg(feature = "mockup")]
pub(crate) fn send_notes(text: String) -> crate::Result<super::NotesTo> {
    let mut caller = Context::new(false, None).caller()?;
    if caller.pane_id.is_none() {
        return Err(crate::Error::ControlRejected {
            code: ErrorCode::InvalidRequest,
            message: "Not running in a Herdr pane".into(),
        });
    }
    caller.daemon_socket = Some(notes_daemon()?);
    match send(&Request::Notes(super::protocol::NotesRequest {
        caller,
        text,
    }))? {
        Response::NotesSent { to } => Ok(to),
        response => Err(rejected(response)),
    }
}

/// The exit status an error maps to.
pub(crate) fn status(error: &crate::Error) -> u8 {
    match error {
        crate::Error::InvalidBrowserUrl | crate::Error::InvalidLocalPage => exit::USAGE,
        crate::Error::ControlUnavailable { .. } => exit::NOT_RUNNING,
        crate::Error::ControlUnsupported => exit::UNSUPPORTED,
        crate::Error::ControlRejected { code, .. } => match code {
            ErrorCode::InvalidUrl => exit::USAGE,
            ErrorCode::NotFound | ErrorCode::WorkspaceNotFound | ErrorCode::NoWindow => {
                exit::NOT_FOUND
            }
            ErrorCode::Busy | ErrorCode::WindowBusy | ErrorCode::TabLimit => exit::BUSY,
            ErrorCode::Timeout => exit::TIMEOUT,
            ErrorCode::Unsupported => exit::UNSUPPORTED,
            ErrorCode::InvalidRequest | ErrorCode::Failed => exit::REFUSED,
        },
        _ => exit::REFUSED,
    }
}

/// The error's code as JSON names it.
pub(crate) fn code(error: &crate::Error) -> &'static str {
    match status(error) {
        exit::USAGE => "usage",
        exit::NOT_RUNNING => "not_running",
        exit::NOT_FOUND => "not_found",
        exit::BUSY => "busy",
        exit::TIMEOUT => "timeout",
        exit::UNSUPPORTED => "unsupported",
        _ => "refused",
    }
}

/// Text for the caller's terminal: lines and tabs stay, every other control
/// or direction override goes, as app and terminal text is untrusted.
pub(crate) fn printable(text: &str, limit: usize) -> String {
    text.chars()
        .take(limit)
        .filter(|c| matches!(c, '\n' | '\t') || !crate::notifications::unsafe_char(*c))
        .collect()
}

/// Successful output in full: a terminal gets it without controls, which
/// could drive the terminal, and a pipe or file gets it unchanged, so a
/// patch from `checkpoint diff` applies byte for byte. App answers are
/// already bounded by the socket's message limit.
fn for_terminal(text: &str, terminal: bool) -> std::borrow::Cow<'_, str> {
    if terminal {
        printable(text, usize::MAX).into()
    } else {
        text.into()
    }
}

/// Prints the result and gives the exit status. Text that came from the
/// app or the terminal is made safe before it reaches the caller's terminal.
fn finish(result: crate::Result<Output>, json: bool) -> ExitCode {
    match result {
        Ok(output) if json => {
            println!("{}", output.json);
            ExitCode::from(output.status)
        }
        Ok(Output {
            bytes: Some(bytes),
            status,
            ..
        }) if !std::io::stdout().is_terminal() => {
            let mut stdout = std::io::stdout().lock();
            if let Err(error) = stdout.write_all(&bytes).and_then(|()| stdout.flush()) {
                eprintln!("{error}");
                return ExitCode::from(exit::REFUSED);
            }
            ExitCode::from(status)
        }
        Ok(output) => {
            if !output.text.is_empty() {
                if output.status == exit::NOTHING {
                    eprintln!(
                        "{}",
                        for_terminal(&output.text, std::io::stderr().is_terminal())
                    );
                } else {
                    println!(
                        "{}",
                        for_terminal(&output.text, std::io::stdout().is_terminal())
                    );
                }
            }
            ExitCode::from(output.status)
        }
        Err(error) => {
            let message = crate::notifications::safe_text(&error.to_string(), 4096);
            if json {
                println!(
                    "{}",
                    serde_json::json!({ "error": { "code": code(&error), "message": message } })
                );
            } else {
                eprintln!("{message}");
            }
            ExitCode::from(status(&error))
        }
    }
}

/// Runs a control command without starting GPUI.
pub(crate) fn run(invocation: Invocation) -> ExitCode {
    let context = Context::new(invocation.json, invocation.window);
    match invocation.command {
        ControlCommand::Help(family) => {
            println!("{}", help::usage(family));
            ExitCode::SUCCESS
        }
        ControlCommand::Browser(BrowserCommand::Help) => {
            println!("{}", help::usage(Some("browser")));
            ExitCode::SUCCESS
        }
        ControlCommand::Skill | ControlCommand::Browser(BrowserCommand::Skill) => {
            print!(
                "{}",
                crate::agent_skill::text(std::env::current_exe().ok().as_deref())
            );
            ExitCode::SUCCESS
        }
        ControlCommand::Browser(BrowserCommand::Example) => {
            print!("{}", browser::EXAMPLE);
            ExitCode::SUCCESS
        }
        // Standard output belongs to the protocol until the client hangs up.
        ControlCommand::Mcp(McpCommand::Serve) => crate::mcp::serve(),
        command => finish(dispatch(command, &context), context.json),
    }
}

/// Runs a command and returns what it printed, for `run` and for the tools
/// of `ofa mcp`, which answer with the same text and data.
pub(crate) fn dispatch(command: ControlCommand, context: &Context) -> crate::Result<Output> {
    match command {
        ControlCommand::Help(family) => Ok(Output::message(help::usage(family))),
        ControlCommand::Browser(BrowserCommand::Help) => {
            Ok(Output::message(help::usage(Some("browser"))))
        }
        ControlCommand::Skill | ControlCommand::Browser(BrowserCommand::Skill) => {
            Ok(Output::message(crate::agent_skill::text(
                std::env::current_exe().ok().as_deref(),
            )))
        }
        ControlCommand::Browser(BrowserCommand::Example) => Ok(Output::message(browser::EXAMPLE)),
        ControlCommand::Mcp(command) => crate::mcp::command(command),
        ControlCommand::Browser(command) => browser::run(command, context),
        ControlCommand::Status => app::status(context),
        ControlCommand::App(command) => app::app(command, context),
        ControlCommand::Autostart(command) => app::autostart(command, context),
        ControlCommand::Window(command) => app::window(command, context),
        ControlCommand::Ui(command) => app::ui(command, context),
        ControlCommand::Run { name } => app::run_command(&name, context),
        ControlCommand::Commands => local::commands(),
        ControlCommand::Tab(command) => tabs::tab(command, context),
        ControlCommand::Workspace(crate::cli::control::WorkspaceCommand::Close { .. }) => {
            Err(crate::Error::ControlRejected {
                code: ErrorCode::InvalidRequest,
                message: "Close a workspace in OFA, or from a paired device with remote confirm enabled".into(),
            })
        }
        ControlCommand::Worktree(crate::cli::control::WorktreeCommand::Remove { .. }) => {
            Err(crate::Error::ControlRejected {
                code: ErrorCode::InvalidRequest,
                message: "Remove a worktree in OFA, or from a paired device with remote confirm enabled".into(),
            })
        }
        ControlCommand::Code(command) => tabs::code(command, context),
        ControlCommand::Devices => tabs::devices(context),
        ControlCommand::Grid => tabs::grid(context),
        ControlCommand::Orchestrator(command) => tabs::orchestrator(command, context),
        ControlCommand::Timeline {
            run,
            repo,
            after,
            limit,
            find,
        } => local::timeline(&run, repo.as_deref(), after, limit, find.as_deref()),
        ControlCommand::Review(ReviewCommand::Open { shows, repo }) => {
            tabs::review(shows, repo.as_deref(), context)
        }
        ControlCommand::Review(ReviewCommand::Verdict {
            verdict,
            run,
            repo,
            note,
        }) => local::verdict(verdict, &run, repo.as_deref(), note.as_deref(), context),
        ControlCommand::Gate(GateCommand::Status { run, repo }) => {
            local::gate_status(&run, repo.as_deref())
        }
        ControlCommand::Gate(GateCommand::Run { gate, run }) => context.act(
            Request::Work,
            crate::control::protocol::work::WorkOp::Gate { run, gate },
        ),
        ControlCommand::Budget => local::budget(),
        ControlCommand::Guard(command) => local::guard(command, context),
        ControlCommand::Cost { run, repo, since } => {
            local::cost(run.as_deref(), repo.as_deref(), since)
        }
        ControlCommand::Retry { run, repo } => local::retry(&run, repo.as_deref(), context),
        ControlCommand::Digest { company, since } => local::digest(company.as_deref(), since),
        ControlCommand::Notes(command) => work::notes(command, context),
        ControlCommand::Feedback { wait } => browser::feedback(wait, context),
        ControlCommand::Checkpoint(command) => work::checkpoint(command, context),
        ControlCommand::Scripts { kind } => work::scripts(kind, context),
        ControlCommand::Teleport { worktree, host } => {
            work::teleport(worktree.as_deref(), host, context)
        }
        ControlCommand::FanOut(fan_out) => work::fan_out(fan_out, context),
        ControlCommand::Persona(command) => local::persona(&command),
        ControlCommand::Company(command) => local::company(&command),
        ControlCommand::Org(command) => local::org(&command),
        ControlCommand::Routine(command) => local::routine(command, context),
        ControlCommand::Assist(command) => local::assist(&command),
        ControlCommand::Autopilot(command) => local::autopilot(command, context),
        ControlCommand::Cleanup(command) => cleanup::cleanup(command, context),
        ControlCommand::Claude(command) => claude::claude(command, context),
        ControlCommand::Task(command) => tasks::task(command, context),
        ControlCommand::Favorite(command) => favorite::favorite(command, context),
        ControlCommand::Security(command) => security::security(command, context),
        ControlCommand::Remote(command) => local::remote(command, context),
        ControlCommand::Db(command) => local::db(command, context),
        ControlCommand::Discord(command) => local::discord(command, context),
        ControlCommand::Notebook(command) => local::notebook(command),
        ControlCommand::Git(command) => hosts::git(command, context),
        ControlCommand::Pr(command) => hosts::pr(command, context),
        ControlCommand::Host(command) => hosts::host(command, context),
        ControlCommand::Ports(command) => hosts::ports(command, context),
        ControlCommand::Processes(command) => match command {
            crate::cli::control::ProcessesCommand::List { pane } => {
                local::processes(pane.as_deref(), context)
            }
            crate::cli::control::ProcessesCommand::Kill { .. } => {
                Err(crate::Error::ControlRejected {
                    code: ErrorCode::InvalidRequest,
                    message: "Kill a process from OFA's Processes panel, or from a paired device with remote confirm enabled".into(),
                })
            }
        },
        ControlCommand::Usage => hosts::usage(context),
        ControlCommand::System => hosts::system(context),
        ControlCommand::Search {
            files,
            query,
            limit,
            repo,
        } => local::search(files, &query, limit, repo.as_deref(), context),
        ControlCommand::Config(command) => settings::config(command, context),
        ControlCommand::Theme(command) => settings::theme(command, context),
        ControlCommand::Font(command) => settings::font(command, context),
        ControlCommand::Keybinds(command) => settings::keybinds(command, context),
        ControlCommand::Caffeine(command) => settings::caffeine(command, context),
        ControlCommand::Sound(command) => settings::sound(command, context),
        ControlCommand::Bell => settings::bell(context),
        ControlCommand::Events {
            after,
            follow,
            wait,
            kinds,
        } => events::events(after, follow, wait, kinds, context),
        ControlCommand::Wait { what, timeout } => events::wait(what, timeout, context),
        ControlCommand::Logs { path, lines } => local::logs(path, lines, context),
        ControlCommand::Update(command) => settings::update(command, context),
        ControlCommand::Diagnostics { output } => local::diagnostics(&output),
        ControlCommand::Integrations(command) => settings::integrations(command, context),
        ControlCommand::Skills(command) => local::skills(command),
        ControlCommand::K8s(command) => local::k8s(command),
        ControlCommand::ArgoCd(command) => local::argocd(command),
        ControlCommand::Grafana(command) => local::grafana(command),
        ControlCommand::Lessons(command) => local::lessons(command, context),
        ControlCommand::Docs(command) => local::docs(command, context),
        ControlCommand::Message(command) => local::message(command, context),
    }
}

#[cfg(test)]
mod tests;
