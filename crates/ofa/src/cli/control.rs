//! `OFA <command> ...`: commands answered by the running app, or by
//! this process from the app's own files, without starting GPUI. Herdr's own
//! CLI already drives workspaces, tabs, panes, agents, and notifications;
//! these cover what only this client knows or draws.
mod app;
mod assist;
mod autopilot;
mod browser;
mod claude;
mod cleanup;
mod company;
mod db;
mod discord;
mod docs;
mod favorite;
mod gate;
mod guard;
mod hosts;
mod lessons;
mod mcp;
mod message;
mod notebook;
mod persona;
mod remote;
mod review;
mod routine;
mod security;
mod services;
mod settings;
mod skills;
mod tabs;
mod task;
mod work;

use super::CliError;
pub(crate) use super::args::Args;
pub use crate::control::{Cursor, EventKind, FontSize, Script, Size, Sound, Switch};
pub use app::{AppCommand, AutostartCommand, UiCommand, WindowCommand};
pub use assist::AssistCommand;
pub use autopilot::AutopilotCommand;
pub use browser::{BrowserCommand, Placement};
pub use claude::ClaudeCommand;
pub use cleanup::CleanupCommand;
pub use company::{CompanyCommand, OrgCommand};
pub use db::DbCommand;
pub use discord::DiscordCommand;
pub use docs::DocsCommand;
pub use favorite::FavoriteCommand;
pub use gate::GateCommand;
pub use guard::GuardCommand;
pub use hosts::{
    GitCommand, HostCommand, MAX_COMMIT_MESSAGE, PortsCommand, PrCommand, PrReviewKind,
};
pub use lessons::{LessonPick, LessonsCommand};
pub use mcp::{McpClient, McpCommand};
pub use message::MessageCommand;
pub use notebook::NotebookCommand;
pub use persona::PersonaCommand;
pub use remote::RemoteCommand;
#[cfg(test)]
pub use review::MAX_NOTE;
pub use review::{ReviewCommand, ReviewShows};
pub use routine::RoutineCommand;
pub use security::SecurityCommand;
pub use services::{ArgoCdCommand, GrafanaCommand, K8sCommand};
pub use settings::{
    CaffeineCommand, ConfigCommand, IntegrationsCommand, KeybindsCommand, SoundCommand,
    ThemeCommand, UpdateCommand,
};
pub use skills::{SkillTarget, SkillsCommand};
use std::ffi::OsString;
pub use tabs::{
    CodeCommand, FileAt, Items, OrchestratorCommand, TabCommand, WorkspaceCommand, WorktreeCommand,
};
pub use task::{ReportText, TaskCommand};
pub(crate) use work::MAX_TEXT;
pub use work::{CheckpointCommand, FanOut, NotesCommand, WaitFor};

/// What to do, and how the answer is printed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub command: ControlCommand,
    /// Print the answer as one JSON document instead of text.
    pub json: bool,
    /// The window to act in, by the ID `window list` prints. Absent, the
    /// window showing the caller's workspace (none: refused), or outside
    /// Herdr the frontmost one.
    pub window: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlCommand {
    /// Usage for every command, or for one family.
    Help(Option<&'static str>),
    Status,
    Skill,
    Browser(BrowserCommand),
    App(AppCommand),
    Autostart(AutostartCommand),
    Window(WindowCommand),
    Ui(UiCommand),
    Tab(TabCommand),
    Workspace(WorkspaceCommand),
    Worktree(WorktreeCommand),
    Code(CodeCommand),
    Devices,
    Grid,
    Orchestrator(OrchestratorCommand),
    /// A run's timeline from OFA's ledger, answered here.
    Timeline {
        run: String,
        /// A checkout whose repository the run must belong to.
        repo: Option<std::path::PathBuf>,
        after: Option<i64>,
        limit: usize,
        /// Keep only the entries that mention this text.
        find: Option<String>,
    },
    /// Dispatch the issue of an ended run again, in the app's own dialog.
    Retry {
        run: String,
        /// A checkout whose repository the run must belong to.
        repo: Option<std::path::PathBuf>,
    },
    /// What happened for a company since a day, answered here.
    Digest {
        company: Option<String>,
        /// The first day counted; today when absent.
        since: Option<chrono::NaiveDate>,
    },
    Review(ReviewCommand),
    Gate(GateCommand),
    /// The active company's spend against its budgets, answered here.
    Budget,
    /// The optional pre-push guard of agent worktrees, answered here.
    Guard(GuardCommand),
    /// Estimated agent spend from OFA's ledger, answered here.
    Cost {
        run: Option<String>,
        /// A checkout whose repository the spend must belong to.
        repo: Option<std::path::PathBuf>,
        /// The first local day counted.
        since: Option<chrono::NaiveDate>,
    },
    Notes(NotesCommand),
    /// Every kind of note the user sent this pane: page, review, terminal.
    Feedback {
        wait: u64,
    },
    Checkpoint(CheckpointCommand),
    /// List the scripts, or run one.
    Scripts {
        kind: Option<Script>,
    },
    Teleport {
        worktree: Option<String>,
        host: String,
    },
    FanOut(FanOut),
    Persona(PersonaCommand),
    Company(CompanyCommand),
    Org(OrgCommand),
    Routine(RoutineCommand),
    /// Ask the company's helper model to prepare data, answered here.
    Assist(AssistCommand),
    Autopilot(AutopilotCommand),
    /// The Clean up drawer: open it, or read what it found.
    Cleanup(CleanupCommand),
    /// The Claude Code session of a pane, or the Claude session drawer.
    Claude(ClaudeCommand),
    /// The agent dispatch hub: a supervisor's task tree and its sub-agents.
    Task(TaskCommand),
    /// Star or unstar an agent, or list the starred ones.
    Favorite(FavoriteCommand),
    /// The Dependabot alerts the app's Security tab last read.
    Security(SecurityCommand),
    /// Remote control from a phone: status answered here, or the window.
    Remote(RemoteCommand),
    /// Saved database connections: listed here, or one opened in the app.
    Db(DbCommand),
    /// Link an agent tab to a Discord channel: setup here, link in the app.
    Discord(DiscordCommand),
    /// Notes, prompts and tasks kept in the notebook folder.
    Notebook(NotebookCommand),
    Git(GitCommand),
    Pr(PrCommand),
    Host(HostCommand),
    Ports(PortsCommand),
    Processes(ProcessesCommand),
    Usage,
    System,
    Search {
        files: bool,
        query: String,
        limit: usize,
        repo: Option<std::path::PathBuf>,
    },
    Config(ConfigCommand),
    Theme(ThemeCommand),
    Font(ThemeCommand),
    Keybinds(KeybindsCommand),
    Caffeine(CaffeineCommand),
    Sound(SoundCommand),
    Bell,
    Events {
        after: Option<Cursor>,
        follow: bool,
        wait: u64,
        kinds: Vec<EventKind>,
    },
    Wait {
        what: WaitFor,
        timeout: u64,
    },
    /// Run a command by its `[keybindings]` name, as the palette does.
    Run {
        name: String,
    },
    Commands,
    Logs {
        path: bool,
        lines: usize,
    },
    Update(UpdateCommand),
    Diagnostics {
        output: std::path::PathBuf,
    },
    Integrations(IntegrationsCommand),
    Skills(SkillsCommand),
    K8s(K8sCommand),
    ArgoCd(ArgoCdCommand),
    Grafana(GrafanaCommand),
    Lessons(LessonsCommand),
    Docs(DocsCommand),
    Message(MessageCommand),
    /// Serve OFA's commands to an MCP client, or print the setup for one.
    Mcp(McpCommand),
}

/// The words that start a control command, with a one-line summary each,
/// for the top-level help.
pub const FAMILIES: &[(&str, &str)] = &[
    (
        "status",
        "Whether OFA runs, its version, windows, and hosts",
    ),
    ("skill", "Print the agent skill describing these commands"),
    (
        "browser",
        "Browser tabs: open, reload, list, navigate, page notes",
    ),
    ("app", "Bring the app forward, hide it, or quit it"),
    (
        "autostart",
        "Start OFA at boot (Linux): status, or open its confirm",
    ),
    (
        "window",
        "List, open, focus, close, resize, detach, or reconnect windows",
    ),
    ("workspace", "Close a workspace (remote confirm only)"),
    ("worktree", "Remove a clean worktree (remote confirm only)"),
    ("ui", "Sidebar, status bar, and terminal font size"),
    ("tab", "List, focus, or close the app's own tabs"),
    (
        "code",
        "Show a file in a code tab or open it in your editor",
    ),
    ("devices", "Open the Devices overview"),
    ("grid", "Open the agents grid"),
    (
        "orchestrator",
        "A repository's issues, pull requests, and runs",
    ),
    (
        "timeline",
        "What happened to an agent run: dispatch, prompts, checkpoints, merge",
    ),
    (
        "review",
        "Open the review of the uncommitted changes, or give a run a verdict",
    ),
    (
        "gate",
        "A run's quality gates: their state, or run e2e tests or a code review",
    ),
    (
        "cost",
        "Estimated agent spend per run, from agent transcripts here and on SSH hosts",
    ),
    (
        "budget",
        "The active company's spend against its soft and hard budgets",
    ),
    (
        "guard",
        "The optional pre-push guard of agent worktrees: status, or check a push",
    ),
    ("notes", "Notes kept on worktrees"),
    (
        "feedback",
        "Notes the user sent this pane, from pages, reviews, or terminals",
    ),
    (
        "checkpoint",
        "Agent checkpoints of a checkout: list, take, diff, restore",
    ),
    (
        "scripts",
        "A repository's worktree setup, run, and archive scripts",
    ),
    ("teleport", "Move a worktree to another host"),
    (
        "fan-out",
        "Send one prompt to several agents, each in its own worktree",
    ),
    ("persona", "Bundled agent personas: list them, or print one"),
    (
        "company",
        "Company profiles: list, show, or choose the one agents work for",
    ),
    ("org", "A company's organization chart"),
    (
        "routine",
        "Scheduled routines: list them, or open one's dispatch dialog",
    ),
    (
        "assist",
        "Ask the company's helper model to condense, classify, decide, explain, review code, or summarize",
    ),
    (
        "autopilot",
        "The supervised autopilot: status, waiting proposals, emergency stop",
    ),
    (
        "cleanup",
        "The Clean up drawer: open it, or read what it found; deleting stays in the app",
    ),
    (
        "claude",
        "The Claude Code session of a pane: context, memory, skills, connectors; or open its drawer",
    ),
    (
        "task",
        "Agent tasks: start a supervisor, spawn sub-agents, report, list, show",
    ),
    (
        "favorite",
        "Star an agent so the agents panel and the phone list it first, or list the starred",
    ),
    (
        "security",
        "The Dependabot alerts the orchestrator's Security tab last read",
    ),
    (
        "remote",
        "Remote control from a phone: status, and the window that pairs one",
    ),
    (
        "db",
        "Saved database connections: list them, or open one's client in a tab",
    ),
    (
        "notebook",
        "Notes, prompts for an AI, and tasks kept as Markdown files",
    ),
    (
        "discord",
        "Link an agent tab to a Discord channel: token, allowed users, link",
    ),
    ("git", "Commit or push the focused checkout"),
    ("pr", "The pull request of the caller's branch"),
    ("host", "List the window's hosts, or show one"),
    (
        "ports",
        "Listening ports, and forwarding them to this machine",
    ),
    ("processes", "List or kill processes running under a pane"),
    ("usage", "AI plan usage on the selected host"),
    ("system", "The selected host's load"),
    ("search", "Find a symbol or a file in the focused checkout"),
    ("config", "ofa settings: path, get, set, reload, check"),
    ("theme", "List or choose a color theme"),
    ("font", "List or choose the terminal font"),
    ("keybinds", "List shortcuts and check them for conflicts"),
    ("caffeine", "Keep the machine awake"),
    ("sound", "List or play notification sounds"),
    ("bell", "Ring the terminal bell"),
    ("events", "What happened in the app, as a stream"),
    ("wait", "Wait for feedback, a window, or a tab to close"),
    (
        "run",
        "Run any app command by name, as the command palette does",
    ),
    ("commands", "List the commands `run` accepts"),
    ("logs", "Print or locate the app's log"),
    ("update", "Check for an app update; never installs"),
    ("diagnostics", "Write a redacted bundle for a bug report"),
    ("integrations", "Agent integrations and the agent skill"),
    (
        "docs",
        "Outline the repository's Markdown, or print one section",
    ),
    (
        "lessons",
        "What earlier runs learned about this repository: list, add, edit, forget",
    ),
    (
        "skills",
        "Bundled skills: list, turn on or off by skill or category",
    ),
    (
        "k8s",
        "Kubernetes contexts, namespaces, pods, and deployments",
    ),
    ("argocd", "Argo CD applications, sync, and rollback"),
    ("grafana", "Grafana firing alerts and dashboard search"),
    (
        "retry",
        "Dispatch the issue of an ended run again; the user confirms in the app",
    ),
    (
        "digest",
        "What happened for the company today: spend by member, runs, gates, waiting proposals",
    ),
    (
        "message",
        "Ask to type a line into another agent's pane; the user confirms in the app",
    ),
    (
        "mcp",
        "Serve these commands to an AI client over MCP, or print the setup for one",
    ),
];

/// Whether `args` are a control command asking for JSON, whose errors,
/// usage errors included, are then printed as JSON.
pub fn wants_json(args: &[OsString]) -> bool {
    args.first().is_some_and(is_family) && args.iter().any(|arg| arg == "--json")
}

pub fn is_family(word: &OsString) -> bool {
    FAMILIES.iter().any(|(name, _)| word == *name)
}

/// The longest wait any command accepts, in seconds.
pub const MAX_WAIT: u64 = 600;

fn switch(word: Option<OsString>) -> Result<Switch, CliError> {
    match word.as_ref().and_then(|word| word.to_str()) {
        None => Ok(Switch::Toggle),
        Some("on" | "show") => Ok(Switch::On),
        Some("off" | "hide") => Ok(Switch::Off),
        Some("toggle") => Ok(Switch::Toggle),
        Some(_) => Err(CliError::InvalidValue("on|off|toggle")),
    }
}

fn wait_option(args: &mut Args, flag: &'static str) -> Result<u64, CliError> {
    Ok(args.number(flag, 0..=MAX_WAIT)?.unwrap_or(0))
}

/// A verb that names no subcommand of `family`.
fn unknown(family: &'static str, verb: OsString) -> CliError {
    CliError::UnknownCommand {
        family,
        command: verb,
    }
}

/// Parses everything after the family word. `--json`, `--window ID`, and
/// `--help` may appear anywhere.
pub fn parse(
    family: OsString,
    rest: impl Iterator<Item = OsString>,
) -> Result<Invocation, CliError> {
    let family = FAMILIES
        .iter()
        .map(|(name, _)| *name)
        .find(|name| family == *name)
        .ok_or(CliError::UnknownOption(family))?;
    let mut args = Args::new(rest, family);
    // Browser help stays as it was: any `--help` prints the browser usage.
    if family == "browser" {
        let json = args.flag("--json");
        let window = args.number("--window", 0..=u64::MAX)?;
        return Ok(Invocation {
            command: ControlCommand::Browser(browser::parse(&mut args)?),
            json,
            window,
        });
    }
    if args.wants_help() {
        return Ok(Invocation {
            command: ControlCommand::Help(Some(family)),
            json: false,
            window: None,
        });
    }
    let json = args.flag("--json");
    let window = args.number("--window", 0..=u64::MAX)?;
    let command = command(family, &mut args)?;
    args.finish()?;
    Ok(Invocation {
        command,
        json,
        window,
    })
}

fn command(family: &'static str, args: &mut Args) -> Result<ControlCommand, CliError> {
    Ok(match family {
        "status" => ControlCommand::Status,
        "skill" => ControlCommand::Skill,
        "app" => ControlCommand::App(app::app(args)?),
        "autostart" => ControlCommand::Autostart(app::autostart(args)?),
        "window" => ControlCommand::Window(app::window(args)?),
        "ui" => ControlCommand::Ui(app::ui(args)?),
        "tab" => ControlCommand::Tab(tabs::tab(args)?),
        "code" => ControlCommand::Code(tabs::code(args)?),
        "devices" => {
            tabs::open_only(args)?;
            ControlCommand::Devices
        }
        "grid" => {
            tabs::open_only(args)?;
            ControlCommand::Grid
        }
        "orchestrator" => ControlCommand::Orchestrator(tabs::orchestrator(args)?),
        // Options first, so `--repo PATH` is never taken for the run.
        "timeline" => ControlCommand::Timeline {
            find: args.text_option("--find")?,
            repo: args.option("--repo")?.map(Into::into),
            after: args.number("--after", 0..=i64::MAX)?,
            limit: args
                .number("--limit", 1..=crate::ledger::MAX_ROWS)?
                .unwrap_or(50),
            run: Some(args.required_text("RUN")?)
                .filter(|run| run.chars().count() <= crate::ledger::MAX_RUN_CHARS)
                .ok_or(CliError::InvalidValue("RUN"))?,
        },
        "review" => ControlCommand::Review(review::review(args)?),
        "gate" => ControlCommand::Gate(gate::gate(args)?),
        "budget" => {
            review::budget(args)?;
            ControlCommand::Budget
        }
        "guard" => ControlCommand::Guard(guard::guard(args)?),
        "cost" => ControlCommand::Cost {
            repo: args.option("--repo")?.map(Into::into),
            run: args
                .text_option("--run")?
                .map(|run| {
                    Some(run)
                        .filter(|run| run.chars().count() <= crate::ledger::MAX_RUN_CHARS)
                        .ok_or(CliError::InvalidValue("--run"))
                })
                .transpose()?,
            since: args
                .text_option("--since")?
                .map(|day| {
                    chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d")
                        .map_err(|_| CliError::InvalidValue("--since"))
                })
                .transpose()?,
        },
        "retry" => ControlCommand::Retry {
            repo: args.option("--repo")?.map(Into::into),
            run: Some(args.required_text("RUN")?)
                .filter(|run| run.chars().count() <= crate::ledger::MAX_RUN_CHARS)
                .ok_or(CliError::InvalidValue("RUN"))?,
        },
        "digest" => ControlCommand::Digest {
            company: args.text_option("--company")?,
            since: args
                .text_option("--since")?
                .map(|day| {
                    chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d")
                        .map_err(|_| CliError::InvalidValue("--since"))
                })
                .transpose()?,
        },
        "notes" => ControlCommand::Notes(work::notes(args)?),
        "feedback" => ControlCommand::Feedback {
            wait: wait_option(args, "--wait")?,
        },
        "checkpoint" => ControlCommand::Checkpoint(work::checkpoint(args)?),
        "scripts" => ControlCommand::Scripts {
            kind: work::script_kind(args)?,
        },
        "teleport" => ControlCommand::Teleport {
            host: args
                .text_option("--to")?
                .ok_or(CliError::MissingValue("--to"))?,
            worktree: args.optional_text()?,
        },
        "fan-out" => ControlCommand::FanOut(work::fan_out(args)?),
        "persona" => ControlCommand::Persona(persona::persona(args)?),
        "company" => ControlCommand::Company(company::company(args)?),
        "org" => ControlCommand::Org(company::org(args)?),
        "routine" => ControlCommand::Routine(routine::routine(args)?),
        "assist" => ControlCommand::Assist(assist::assist(args)?),
        "autopilot" => ControlCommand::Autopilot(autopilot::autopilot(args)?),
        "cleanup" => ControlCommand::Cleanup(cleanup::cleanup(args)?),
        "claude" => ControlCommand::Claude(claude::claude(args)?),
        "task" => ControlCommand::Task(task::task(args)?),
        "favorite" => ControlCommand::Favorite(favorite::favorite(args)?),
        "security" => ControlCommand::Security(security::security(args)?),
        "remote" => ControlCommand::Remote(remote::remote(args)?),
        "db" => ControlCommand::Db(db::db(args)?),
        "notebook" => ControlCommand::Notebook(notebook::notebook(args)?),
        "discord" => ControlCommand::Discord(discord::discord(args)?),
        "git" => ControlCommand::Git(hosts::git(args)?),
        "pr" => ControlCommand::Pr(hosts::pr(args)?),
        "host" => ControlCommand::Host(hosts::host(args)?),
        "ports" => ControlCommand::Ports(hosts::ports(args)?),
        "processes" => ControlCommand::Processes(processes(args)?),
        "usage" => ControlCommand::Usage,
        "system" => ControlCommand::System,
        "search" => {
            let files = match args.verb().as_ref().and_then(|verb| verb.to_str()) {
                Some("symbol" | "symbols") => false,
                Some("file" | "files") => true,
                _ => return Err(CliError::InvalidValue("symbol|file")),
            };
            let repo = args.option("--repo")?.map(Into::into);
            ControlCommand::Search {
                limit: args.number("--limit", 1..=200)?.unwrap_or(20),
                query: args.words()?.ok_or(CliError::MissingArgument {
                    command: "search",
                    what: "QUERY",
                })?,
                files,
                repo,
            }
        }
        "config" => ControlCommand::Config(settings::config(args)?),
        "theme" => ControlCommand::Theme(settings::theme(args)?),
        "font" => ControlCommand::Font(settings::theme(args)?),
        "keybinds" => ControlCommand::Keybinds(settings::keybinds(args)?),
        "caffeine" => ControlCommand::Caffeine(settings::caffeine(args)?),
        "sound" => ControlCommand::Sound(settings::sound(args)?),
        "bell" => ControlCommand::Bell,
        "events" => {
            let kinds = args
                .options("--kind")?
                .iter()
                .map(|kind| {
                    kind.to_str()
                        .and_then(|kind| kind.parse().ok())
                        .ok_or(CliError::InvalidValue("--kind"))
                })
                .collect::<Result<_, _>>()?;
            ControlCommand::Events {
                follow: args.flag("--follow"),
                after: args
                    .text_option("--after")?
                    .map(|after| {
                        after
                            .parse()
                            .map_err(|()| CliError::InvalidValue("--after"))
                    })
                    .transpose()?,
                wait: wait_option(args, "--wait")?,
                kinds,
            }
        }
        "wait" => ControlCommand::Wait {
            timeout: args.number("--timeout", 1..=MAX_WAIT)?.unwrap_or(60),
            what: work::wait_for(args)?,
        },
        "run" => ControlCommand::Run {
            name: args.required_text("COMMAND")?,
        },
        "commands" => ControlCommand::Commands,
        "logs" => ControlCommand::Logs {
            path: args.flag("--path"),
            lines: args
                .number("--lines", 1..=crate::diagnostics::TAIL_RECORDS)?
                .unwrap_or(100),
        },
        "update" => ControlCommand::Update(settings::update(args)?),
        "diagnostics" => {
            match args.verb().as_ref().and_then(|verb| verb.to_str()) {
                Some("bundle") => {}
                _ => return Err(CliError::InvalidValue("bundle")),
            }
            ControlCommand::Diagnostics {
                output: args.required("PATH")?.into(),
            }
        }
        "integrations" => ControlCommand::Integrations(settings::integrations(args)?),
        "docs" => ControlCommand::Docs(docs::docs(args)?),
        "lessons" => ControlCommand::Lessons(lessons::lessons(args)?),
        "skills" => ControlCommand::Skills(skills::skills(args)?),
        "k8s" => ControlCommand::K8s(services::k8s(args)?),
        "argocd" => ControlCommand::ArgoCd(services::argocd(args)?),
        "grafana" => ControlCommand::Grafana(services::grafana(args)?),
        "message" => ControlCommand::Message(message::message(args)?),
        "workspace" => ControlCommand::Workspace(tabs::workspace(args)?),
        "worktree" => ControlCommand::Worktree(tabs::worktree(args)?),
        "mcp" => ControlCommand::Mcp(mcp::mcp(args)?),
        _ => return Err(CliError::UnknownOption(family.into())),
    })
}

/// The `processes` command: list the tree under a pane, or ask to kill one
/// child PID (confirmed remotely on a paired device; never a socket call).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProcessesCommand {
    List { pane: Option<String> },
    Kill { pane: Option<String>, pid: u32 },
}

fn processes(args: &mut Args) -> Result<ProcessesCommand, CliError> {
    let pane = args.text_option("--pane")?;
    let Some(verb) = args.verb() else {
        return Ok(ProcessesCommand::List { pane });
    };
    match verb.to_str() {
        Some("list") => Ok(ProcessesCommand::List { pane }),
        Some("kill") => {
            let pid_text = args.required_text("PID")?;
            let pid = pid_text
                .parse::<u32>()
                .ok()
                .filter(|pid| *pid > 0)
                .ok_or(CliError::InvalidValue("PID"))?;
            Ok(ProcessesCommand::Kill { pane, pid })
        }
        _ => Err(unknown("processes", verb)),
    }
}

/// `--for 90m`: seconds, minutes, or hours.
fn duration(text: &str) -> Option<u64> {
    let (number, unit) = text.split_at(text.find(|c: char| !c.is_ascii_digit())?);
    let number: u64 = number.parse().ok()?;
    let seconds = match unit {
        "s" => number,
        "m" => number.checked_mul(60)?,
        "h" => number.checked_mul(3600)?,
        _ => return None,
    };
    (seconds > 0).then_some(seconds)
}
