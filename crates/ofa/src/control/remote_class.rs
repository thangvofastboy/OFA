//! What a command relayed from a paired device may do: the class of every
//! `ofa` command, by an exhaustive `match`, so a new command does not
//! compile until it is classified here. Pure: it reads the parsed command
//! only. The relay checks the rest (that a `--repo` names an open checkout,
//! the device's approval, login, and the terminal gate).
use crate::cli::control::{self as c, ControlCommand as C};
use std::path::PathBuf;

#[cfg(test)]
mod tests;

/// How the relay treats a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    /// Shows something the app holds or works out; changes nothing.
    Read,
    /// Changes something on the computer that is easily undone.
    Act,
    /// Types into terminals or starts agents or commands: the terminal gate.
    Terminal,
    /// Destructive or outward: the caller confirms a ticket naming it.
    RemoteConfirm(Action),
    /// Confirmed only in the app's own dialog on this computer.
    ComputerConfirm,
    Refused(Reason),
}

/// The destructive or outward actions a caller may confirm itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    // keep-sorted start
    ArgoRollback {
        app: String,
        revision: Option<u64>,
    },
    ArgoSync {
        app: String,
    },
    CloseWindow {
        id: Option<u64>,
    },
    CloseWorkspace {
        id: String,
    },
    Detach,
    K8sRestart {
        context: String,
        deployment: String,
        namespace: String,
    },
    K8sScale {
        context: String,
        deployment: String,
        namespace: String,
        replicas: u32,
    },
    KillProcess {
        pane: String,
        pid: u32,
    },
    PrComment {
        body: String,
    },
    PrCreate {
        title: Option<String>,
        body: String,
    },
    PrQueue,
    PrReview {
        kind: c::PrReviewKind,
        body: String,
    },
    Push,
    Quit,
    RemoveWorktree {
        id: String,
    },
    RestoreCheckpoint {
        id: String,
    },
    TaskTidy {
        id: i64,
    },
    // keep-sorted end
}

impl Action {
    /// Short static kind label for audit/notification history; never carries
    /// command bodies, credentials, or terminal output.
    pub(crate) fn summary_kind(&self) -> &'static str {
        match self {
            Self::ArgoRollback { .. } => "argocd_rollback",
            Self::ArgoSync { .. } => "argocd_sync",
            Self::CloseWindow { .. } => "close_window",
            Self::CloseWorkspace { .. } => "close_workspace",
            Self::Detach => "detach",
            Self::K8sRestart { .. } => "k8s_restart",
            Self::K8sScale { .. } => "k8s_scale",
            Self::KillProcess { .. } => "kill_process",
            Self::PrComment { .. } => "pr_comment",
            Self::PrCreate { .. } => "pr_create",
            Self::PrQueue => "pr_queue",
            Self::PrReview { .. } => "pr_review",
            Self::Push => "git_push",
            Self::Quit => "quit",
            Self::RemoveWorktree { .. } => "remove_worktree",
            Self::RestoreCheckpoint { .. } => "restore_checkpoint",
            Self::TaskTidy { .. } => "task_tidy",
        }
    }
}

/// Why a command is not relayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    // keep-sorted start
    /// It reads or changes the caller's own pane, which a relay has none of.
    CallerPane,
    /// It carries or changes a credential or a permission.
    Credentials,
    /// It follows events or waits; a relay answers once.
    Follows,
    /// Help, the skill and the MCP server are served by the caller's own `ofa`.
    Local,
    /// It names a process only by the caller's pane.
    NeedsPane,
    /// It works in a checkout and needs `--repo` naming one the app has open.
    NeedsRepo,
    /// `ofa run` names a command not in the phone's table.
    NotAllowed,
    /// It reads a file outside the checkout.
    OutsideRepo,
    /// The `remote` family stays on the computer itself.
    RemoteFamily,
    /// It reads Git's own folder or a file that commonly holds a secret.
    SecretPath,
    /// A typed route with its own confirm covers it.
    UseTypedRoute,
    /// It writes a path on this computer.
    WritesPath,
    // keep-sorted end
}

impl Reason {
    /// The `error` code a relayed refusal answers with.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::CallerPane => "caller_pane",
            Self::Credentials => "credentials",
            Self::Follows => "follows",
            Self::Local => "local",
            Self::NeedsPane => "needs_pane",
            Self::NeedsRepo => "needs_repo",
            Self::NotAllowed => "not_allowed",
            Self::OutsideRepo => "outside_repo",
            Self::RemoteFamily => "remote_family",
            Self::SecretPath => "secret_path",
            Self::UseTypedRoute => "use_typed_route",
            Self::WritesPath => "writes_path",
        }
    }
}

use Class::{Act, ComputerConfirm, Read, Refused, RemoteConfirm, Terminal};

/// `class` when `repo` is given, else refused for want of one.
fn in_repo(repo: Option<&std::path::Path>, class: Class) -> Class {
    match repo {
        Some(_) => class,
        None => Refused(Reason::NeedsRepo),
    }
}

/// Paths a relayed command reads inside the checkout: relative, never up.
fn inside(path: &std::path::Path) -> bool {
    use std::path::Component;
    path.components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

/// Folders that hold Git's own data or credentials.
const SECRET_FOLDERS: &[&str] = &[".aws", ".git", ".gnupg", ".ssh"];
/// File names that commonly hold a credential.
const SECRET_NAMES: &[&str] = &[
    ".git-credentials",
    ".netrc",
    ".npmrc",
    ".pypirc",
    "credentials",
];
const SECRET_PREFIXES: &[&str] = &[".env", "id_dsa", "id_ecdsa", "id_ed25519", "id_rsa"];
const SECRET_EXTENSIONS: &[&str] = &["key", "p12", "pem", "pfx"];

/// Whether `path` goes into Git's folder or names a file that commonly holds
/// a secret. By name only: the reader still refuses symlinks out of the
/// checkout.
fn secret_like(path: &std::path::Path) -> bool {
    path.iter().any(|part| {
        let part = part.to_string_lossy().to_lowercase();
        let file = std::path::Path::new(&part);
        let stem = file.file_stem().and_then(|stem| stem.to_str());
        let extension = file.extension().and_then(|extension| extension.to_str());
        SECRET_FOLDERS.contains(&part.as_str())
            || SECRET_NAMES.contains(&part.as_str())
            || stem.is_some_and(|stem| stem == "credentials")
            || SECRET_PREFIXES
                .iter()
                .any(|prefix| part.starts_with(prefix))
            || extension.is_some_and(|extension| SECRET_EXTENSIONS.contains(&extension))
    })
}

/// `class` for reading `paths` of `repo`'s checkout: refused when one leaves
/// it or looks like a secret.
fn reads<'a>(
    paths: impl IntoIterator<Item = &'a std::path::Path>,
    repo: Option<&std::path::Path>,
    class: Class,
) -> Class {
    for path in paths {
        if !inside(path) {
            return Refused(Reason::OutsideRepo);
        }
        if secret_like(path) {
            return Refused(Reason::SecretPath);
        }
    }
    in_repo(repo, class)
}

/// Safe dotted keys a paired device may change with `config set`/`unset`.
/// Strict positive allow-list (fail closed): only pure UI/appearance/layout
/// settings, never credentials, permissions, updates, or command hooks.
pub(crate) fn is_remote_writable_config_key(key: &str) -> bool {
    const TOP_LEVEL: &[&str] = &[
        "colorful_icons",
        "contrast",
        "corner_radius",
        "focus_follows_mouse",
        "hide_menu_bar",
        "interface",
        "keep_selection_after_copy",
        "language",
        "layout",
        "show_agent_branches",
        "show_agent_session_titles",
        "show_agents",
        "show_device_icons",
        "show_listening_ports",
        "show_repository_icons",
        "show_sidebar_search",
        "show_sub_agents",
        "show_sub_agents_all",
        "show_sub_agents_expanded",
        "show_system_load",
        "sidebar_layout",
        "sidebar_style",
        "smooth_scroll",
        "theme",
    ];
    const SECTIONS: &[&str] = &[
        "bell",
        "colors",
        "layout",
        "notifications",
        "orchestrator",
        "panes",
        "power",
        "right_bar",
        "sidebar",
        "sound",
        "status_bar",
        "tabs",
        "terminal",
        "terminal_padding",
        "theme_schedule",
        "ui",
        "zen",
    ];
    if key.is_empty() || key.len() > 256 {
        return false;
    }
    if !key.split('.').all(|part| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    }) {
        return false;
    }
    match key.split_once('.') {
        None => TOP_LEVEL.contains(&key),
        Some((section, rest)) => !rest.is_empty() && SECTIONS.contains(&section),
    }
}

/// Rejects `config get` on credential-bearing sections or secret-like keys.
pub(crate) fn is_remote_readable_config_key(key: &str) -> bool {
    const SECRET_SECTIONS: &[&str] = &[
        "databases",
        "discord",
        "github",
        "grafana",
        "linear",
        "remote",
    ];
    const SECRET_WORDS: &[&str] = &[
        "api_key",
        "credential",
        "password",
        "private_key",
        "secret",
        "token",
    ];
    if key.is_empty() || key.len() > 256 {
        return false;
    }
    let first = key.split('.').next().unwrap_or(key);
    if SECRET_SECTIONS.contains(&first) {
        return false;
    }
    key.split('.').all(|part| {
        let lower = part.to_ascii_lowercase();
        !SECRET_WORDS.iter().any(|word| lower.contains(word))
    })
}

pub(crate) fn classify(command: &C) -> Class {
    match command {
        C::Help(_) | C::Skill | C::Mcp(_) => Refused(Reason::Local),
        C::Status | C::Budget | C::Usage | C::System | C::Commands | C::Digest { .. } => Read,
        C::Logs { path: true, .. } => Refused(Reason::Credentials),
        C::Logs { path: false, .. } => Terminal,
        C::Bell => Act,
        C::Browser(command) => browser(command),
        C::App(command) => match command {
            c::AppCommand::Focus | c::AppCommand::Hide => Act,
            c::AppCommand::Quit => RemoteConfirm(Action::Quit),
        },
        C::Autostart(command) => match command {
            c::AutostartCommand::Status => Read,
            c::AutostartCommand::Enable | c::AutostartCommand::Disable => {
                Refused(Reason::Credentials)
            }
        },
        C::Window(command) => match command {
            c::WindowCommand::List => Read,
            c::WindowCommand::Detach => RemoteConfirm(Action::Detach),
            c::WindowCommand::Close { id } => RemoteConfirm(Action::CloseWindow { id: *id }),
            c::WindowCommand::New { .. }
            | c::WindowCommand::Focus { .. }
            | c::WindowCommand::Fullscreen(_)
            | c::WindowCommand::Size(_)
            | c::WindowCommand::Reconnect => Act,
        },
        C::Ui(_) | C::Devices | C::Grid => Act,
        C::Workspace(command) => match command {
            c::WorkspaceCommand::Close { id } => {
                RemoteConfirm(Action::CloseWorkspace { id: id.clone() })
            }
        },
        C::Worktree(command) => match command {
            c::WorktreeCommand::Remove { id } => {
                RemoteConfirm(Action::RemoveWorktree { id: id.clone() })
            }
        },
        C::Tab(command) => match command {
            c::TabCommand::List => Read,
            c::TabCommand::Focus { .. } => Act,
            c::TabCommand::Close { .. } => Refused(Reason::UseTypedRoute),
        },
        C::Code(command) => match command {
            c::CodeCommand::Open { .. } => Act,
            c::CodeCommand::Edit { .. } => Terminal,
            // Any file of the checkout, which an agent could also print.
            c::CodeCommand::Read { path, repo, .. } => {
                reads([path.as_path()], repo.as_deref(), Terminal)
            }
        },
        C::Orchestrator(command) => match command {
            c::OrchestratorCommand::Open { .. } => Act,
            c::OrchestratorCommand::Items { repo, .. } => in_repo(repo.as_deref(), Read),
        },
        C::Timeline { .. } | C::Cost { .. } => Read,
        C::Retry { .. } => Terminal,
        C::Review(command) => match command {
            c::ReviewCommand::Open { repo, .. } => in_repo(repo.as_deref(), Act),
            c::ReviewCommand::Verdict { repo, .. } => in_repo(repo.as_deref(), Act),
        },
        C::Gate(command) => match command {
            c::GateCommand::Status { .. } => Read,
            c::GateCommand::Run { .. } => Terminal,
        },
        C::Guard(command) => match command {
            c::GuardCommand::Status { repo } => in_repo(repo.as_deref(), Read),
            c::GuardCommand::CheckPush { .. } => Refused(Reason::WritesPath),
        },
        C::Notes(command) => match command {
            c::NotesCommand::List => Read,
            // A relay has no pane, so the checkout is named by its workspace.
            c::NotesCommand::Get { workspace: None }
            | c::NotesCommand::Set {
                workspace: None, ..
            }
            | c::NotesCommand::Clear { workspace: None } => Refused(Reason::CallerPane),
            c::NotesCommand::Get { .. } => Read,
            c::NotesCommand::Set { .. } | c::NotesCommand::Clear { .. } => Act,
        },
        C::Feedback { .. } => Refused(Reason::CallerPane),
        C::Checkpoint(command) => match command {
            c::CheckpointCommand::List | c::CheckpointCommand::Diff { .. } => Read,
            c::CheckpointCommand::Create { .. } => Act,
            c::CheckpointCommand::Restore { id: Some(id) } => {
                RemoteConfirm(Action::RestoreCheckpoint { id: id.clone() })
            }
            c::CheckpointCommand::Restore { id: None } => ComputerConfirm,
        },
        C::Scripts { kind } => match kind {
            None => Read,
            Some(_) => Terminal,
        },
        // It copies a checkout to another host.
        C::Teleport { .. } => ComputerConfirm,
        C::FanOut(_) | C::Assist(_) => Terminal,
        C::Persona(_) | C::Org(_) | C::Security(_) => Read,
        C::Company(command) => match command {
            c::CompanyCommand::List
            | c::CompanyCommand::Show { .. }
            | c::CompanyCommand::Templates => Read,
            c::CompanyCommand::Init { .. } | c::CompanyCommand::Use { .. } => Act,
            c::CompanyCommand::Generate { .. } => Terminal,
        },
        C::Routine(command) => match command {
            c::RoutineCommand::List { .. } => Read,
            c::RoutineCommand::Run { .. } => Terminal,
        },
        C::Autopilot(command) => match command {
            c::AutopilotCommand::Status => Read,
            c::AutopilotCommand::Queue | c::AutopilotCommand::Stop => Act,
        },
        C::Cleanup(command) => match command {
            c::CleanupCommand::Auto
            | c::CleanupCommand::Junk { .. }
            | c::CleanupCommand::Status { .. } => Read,
            c::CleanupCommand::Open => Act,
        },
        C::Claude(command) => match command {
            c::ClaudeCommand::Activity { .. } | c::ClaudeCommand::Status { .. } => Read,
            c::ClaudeCommand::Open => Act,
        },
        C::Task(command) => task(command),
        C::Favorite(command) => match command {
            c::FavoriteCommand::Status => Read,
            c::FavoriteCommand::Set { .. } => Act,
        },
        C::Remote(_) => Refused(Reason::RemoteFamily),
        C::Db(command) => match command {
            c::DbCommand::List => Read,
            c::DbCommand::Open { .. } | c::DbCommand::Test { .. } => Act,
        },
        C::Discord(command) => match command {
            c::DiscordCommand::Status => Read,
            c::DiscordCommand::Allow { .. }
            | c::DiscordCommand::Disable
            | c::DiscordCommand::Disallow { .. }
            | c::DiscordCommand::Enable
            | c::DiscordCommand::Forget
            | c::DiscordCommand::Link { .. }
            | c::DiscordCommand::Token
            | c::DiscordCommand::Unlink => Refused(Reason::Credentials),
        },
        C::Notebook(command) => match command {
            c::NotebookCommand::List { .. }
            | c::NotebookCommand::Show { .. }
            | c::NotebookCommand::Path { .. } => Read,
            c::NotebookCommand::Add { .. }
            | c::NotebookCommand::Done { .. }
            | c::NotebookCommand::Pin { .. }
            | c::NotebookCommand::Remove { .. } => Act,
        },
        C::Git(command) => match command {
            // It runs the checkout's hooks and stages everything.
            c::GitCommand::Commit { .. } => Terminal,
            c::GitCommand::Push => RemoteConfirm(Action::Push),
        },
        C::Pr(command) => match command {
            c::PrCommand::Status
            | c::PrCommand::Checks
            | c::PrCommand::Comments
            | c::PrCommand::Log(_) => Read,
            c::PrCommand::Open => Act,
            c::PrCommand::Queue => RemoteConfirm(Action::PrQueue),
            c::PrCommand::Create { title, body } => RemoteConfirm(Action::PrCreate {
                title: title.clone(),
                body: body.clone(),
            }),
            c::PrCommand::Comment { body } => {
                RemoteConfirm(Action::PrComment { body: body.clone() })
            }
            c::PrCommand::Review { kind, body } => RemoteConfirm(Action::PrReview {
                kind: *kind,
                body: body.clone(),
            }),
            c::PrCommand::Merge(_) => ComputerConfirm,
        },
        C::Host(command) => match command {
            c::HostCommand::List => Read,
            c::HostCommand::Select { .. } => Act,
        },
        C::Ports(command) => match command {
            c::PortsCommand::List => Read,
            c::PortsCommand::Unforward(_) | c::PortsCommand::Open(_) => Act,
            c::PortsCommand::Forward(_) => ComputerConfirm,
        },
        C::Processes(command) => match command {
            c::ProcessesCommand::List { pane: Some(_) } => Read,
            c::ProcessesCommand::List { pane: None } => Refused(Reason::NeedsPane),
            c::ProcessesCommand::Kill {
                pane: Some(pane),
                pid,
            } => RemoteConfirm(Action::KillProcess {
                pane: pane.clone(),
                pid: *pid,
            }),
            c::ProcessesCommand::Kill { pane: None, .. } => Refused(Reason::NeedsPane),
        },
        // Needs `--repo` when relayed so it searches an open checkout.
        C::Search { repo, .. } => in_repo(repo.as_deref(), Read),
        C::Config(command) => match command {
            c::ConfigCommand::Path | c::ConfigCommand::Check => Read,
            c::ConfigCommand::Get(key) => {
                if is_remote_readable_config_key(key) {
                    Read
                } else {
                    Refused(Reason::Credentials)
                }
            }
            c::ConfigCommand::Reload => Act,
            c::ConfigCommand::Set { key, .. } | c::ConfigCommand::Unset(key) => {
                if is_remote_writable_config_key(key) {
                    Act
                } else {
                    Refused(Reason::Credentials)
                }
            }
        },
        C::Theme(command) | C::Font(command) => match command {
            c::ThemeCommand::List => Read,
            c::ThemeCommand::Set { .. } => Act,
        },
        C::Keybinds(_) => Read,
        C::Caffeine(command) => match command {
            c::CaffeineCommand::Status => Read,
            c::CaffeineCommand::Set { .. } => Act,
        },
        C::Sound(command) => match command {
            c::SoundCommand::List => Read,
            c::SoundCommand::Play { .. } => Act,
        },
        C::Events { follow, .. } => match follow {
            true => Refused(Reason::Follows),
            false => Read,
        },
        C::Wait { .. } => Refused(Reason::Follows),
        C::Run { name } => match crate::remote::desk_allows(name) {
            true => Act,
            false => Refused(Reason::NotAllowed),
        },
        C::Update(command) => match command {
            c::UpdateCommand::Status | c::UpdateCommand::Check => Read,
            c::UpdateCommand::Install => ComputerConfirm,
        },
        C::Diagnostics { .. } => Refused(Reason::WritesPath),
        C::Integrations(command) => match command {
            c::IntegrationsCommand::List => Read,
            c::IntegrationsCommand::InstallSkill => ComputerConfirm,
        },
        C::Skills(command) => match command {
            c::SkillsCommand::List | c::SkillsCommand::Packs => Read,
            c::SkillsCommand::Set { .. } => Act,
        },
        C::K8s(command) => match command {
            c::K8sCommand::Contexts
            | c::K8sCommand::Namespaces { .. }
            | c::K8sCommand::Pods { .. } => Read,
            c::K8sCommand::Scale {
                context,
                namespace,
                deployment,
                replicas,
            } => RemoteConfirm(Action::K8sScale {
                context: context.clone(),
                namespace: namespace.clone(),
                deployment: deployment.clone(),
                replicas: *replicas,
            }),
            c::K8sCommand::Restart {
                context,
                namespace,
                deployment,
            } => RemoteConfirm(Action::K8sRestart {
                context: context.clone(),
                namespace: namespace.clone(),
                deployment: deployment.clone(),
            }),
        },
        C::ArgoCd(command) => match command {
            c::ArgoCdCommand::Apps => Read,
            c::ArgoCdCommand::Sync { app } => RemoteConfirm(Action::ArgoSync { app: app.clone() }),
            c::ArgoCdCommand::Rollback { app, revision } => RemoteConfirm(Action::ArgoRollback {
                app: app.clone(),
                revision: *revision,
            }),
        },
        C::Grafana(_) => Read,
        C::Lessons(command) => match command {
            c::LessonsCommand::List { repo } | c::LessonsCommand::Search { repo, .. } => {
                in_repo(repo.as_deref(), Read)
            }
            c::LessonsCommand::Add { repo, .. }
            | c::LessonsCommand::Edit { repo, .. }
            | c::LessonsCommand::Forget { repo, .. } => in_repo(repo.as_deref(), Act),
        },
        C::Docs(command) => match command {
            c::DocsCommand::Outline { files, repo } => {
                reads(files.iter().map(PathBuf::as_path), repo.as_deref(), Read)
            }
            c::DocsCommand::Section { file, repo, .. } => {
                reads([file.as_path()], repo.as_deref(), Read)
            }
        },
        C::Message(command) => match command {
            c::MessageCommand::Log { .. } => Read,
            c::MessageCommand::Revoke => Act,
            // It types into another agent's pane.
            c::MessageCommand::Send { .. } => Terminal,
        },
    }
}

/// The checkout a command names with `--repo`, which the relay must find
/// open before it runs. Families whose commands take no `--repo` are not
/// looked into: a `--repo` added to one must be added here too.
pub(crate) fn repo_of(command: &C) -> Option<&std::path::Path> {
    let repo = match command {
        C::Timeline { repo, .. } | C::Cost { repo, .. } | C::Retry { repo, .. } => repo,
        C::Review(c::ReviewCommand::Open { repo, .. } | c::ReviewCommand::Verdict { repo, .. })
        | C::Gate(c::GateCommand::Status { repo, .. })
        | C::Guard(c::GuardCommand::Status { repo })
        | C::Orchestrator(c::OrchestratorCommand::Items { repo, .. })
        | C::Lessons(
            c::LessonsCommand::Add { repo, .. }
            | c::LessonsCommand::Edit { repo, .. }
            | c::LessonsCommand::Forget { repo, .. }
            | c::LessonsCommand::List { repo }
            | c::LessonsCommand::Search { repo, .. },
        )
        | C::Docs(c::DocsCommand::Outline { repo, .. } | c::DocsCommand::Section { repo, .. })
        | C::Code(c::CodeCommand::Read { repo, .. })
        | C::Search { repo, .. } => repo,
        _ => return None,
    };
    repo.as_deref()
}

fn browser(command: &c::BrowserCommand) -> Class {
    use c::BrowserCommand as B;
    match command {
        B::Skill | B::Example | B::Help => Refused(Reason::Local),
        B::Feedback { .. } => Refused(Reason::CallerPane),
        B::Screenshot { path: Some(_), .. } => Refused(Reason::WritesPath),
        B::Screenshot { path: None, .. } | B::List | B::Text { .. } => Read,
        B::Open { .. }
        | B::Reload
        | B::Close { .. }
        | B::Navigate { .. }
        | B::Back { .. }
        | B::Forward { .. } => Act,
    }
}

fn task(command: &c::TaskCommand) -> Class {
    use c::TaskCommand as T;
    match command {
        T::List { .. } | T::Show { .. } => Read,
        T::Open { .. } => Act,
        T::Start { .. } => Terminal,
        T::Cancel { .. } => Refused(Reason::UseTypedRoute),
        T::Tidy { id } => RemoteConfirm(Action::TaskTidy { id: *id }),
        T::Report { .. } | T::Spawn { .. } => Refused(Reason::CallerPane),
        T::Wait { .. } => Refused(Reason::Follows),
    }
}
