//! The programs OFA works with, found on `PATH`, and the command that installs
//! a missing one. Nothing here runs a command: the dialog types the command
//! into a terminal after a click, so the user sees it and answers any prompt.
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Need {
    /// OFA is of little use without it.
    Required,
    Optional,
}

/// A package manager that installs by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Manager {
    Brew,
    Apt,
    Dnf,
    Pacman,
}

impl Manager {
    /// Tried in this order: Homebrew installs without sudo, so it goes first.
    const ALL: [Self; 4] = [Self::Brew, Self::Apt, Self::Dnf, Self::Pacman];

    fn binary(self) -> &'static str {
        match self {
            Self::Brew => "brew",
            Self::Apt => "apt-get",
            Self::Dnf => "dnf",
            Self::Pacman => "pacman",
        }
    }

    fn command(self, package: &str) -> String {
        match self {
            Self::Brew => format!("brew install {package}"),
            Self::Apt => format!("sudo apt-get install -y {package}"),
            Self::Dnf => format!("sudo dnf install -y {package}"),
            Self::Pacman => format!("sudo pacman -S --noconfirm {package}"),
        }
    }
}

/// Package names by manager; `None` where the manager does not ship the tool.
struct Packages {
    brew: Option<&'static str>,
    apt: Option<&'static str>,
    dnf: Option<&'static str>,
    pacman: Option<&'static str>,
}

impl Packages {
    const NONE: Self = Self {
        brew: None,
        apt: None,
        dnf: None,
        pacman: None,
    };

    fn of(&self, manager: Manager) -> Option<&'static str> {
        match manager {
            Manager::Brew => self.brew,
            Manager::Apt => self.apt,
            Manager::Dnf => self.dnf,
            Manager::Pacman => self.pacman,
        }
    }
}

pub(crate) struct Tool {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    /// Why OFA wants it, in English; shown translated.
    pub(crate) why: &'static str,
    pub(crate) need: Need,
    binary: &'static str,
    packages: Packages,
    /// A one-line installer for a tool no package manager carries; it needs `curl`.
    script: Option<&'static str>,
    /// Where to read how to install it by hand.
    url: Option<&'static str>,
}

pub(crate) const TOOLS: &[Tool] = &[
    Tool {
        id: "herdr",
        name: "Herdr",
        why: "The daemon that owns your terminals; OFA is its window.",
        need: Need::Required,
        binary: "herdr",
        packages: Packages {
            brew: Some("herdr"),
            ..Packages::NONE
        },
        script: None,
        url: Some("https://herdr.dev"),
    },
    Tool {
        id: "git",
        name: "Git",
        why: "Worktrees, branches, checkpoints and repository status all use it.",
        need: Need::Required,
        binary: "git",
        packages: Packages {
            brew: Some("git"),
            apt: Some("git"),
            dnf: Some("git"),
            pacman: Some("git"),
        },
        script: None,
        url: Some("https://git-scm.com/downloads"),
    },
    Tool {
        id: "ssh",
        name: "OpenSSH",
        why: "Connects to remote devices.",
        need: Need::Optional,
        binary: "ssh",
        packages: Packages {
            brew: Some("openssh"),
            apt: Some("openssh-client"),
            dnf: Some("openssh-clients"),
            pacman: Some("openssh"),
        },
        script: None,
        url: None,
    },
    Tool {
        id: "gh",
        name: "GitHub CLI",
        why: "Pull requests and issues on GitHub.",
        need: Need::Optional,
        binary: "gh",
        packages: Packages {
            brew: Some("gh"),
            apt: Some("gh"),
            dnf: Some("gh"),
            pacman: Some("github-cli"),
        },
        script: None,
        url: Some("https://cli.github.com"),
    },
    Tool {
        id: "glab",
        name: "GitLab CLI",
        why: "Merge requests and issues on GitLab.",
        need: Need::Optional,
        binary: "glab",
        packages: Packages {
            brew: Some("glab"),
            dnf: Some("glab"),
            pacman: Some("glab"),
            ..Packages::NONE
        },
        script: None,
        url: Some("https://gitlab.com/gitlab-org/cli#installation"),
    },
    Tool {
        id: "nvim",
        name: "Neovim",
        why: "The editor that opens when you click a file path in a terminal.",
        need: Need::Optional,
        binary: "nvim",
        packages: Packages {
            brew: Some("neovim"),
            apt: Some("neovim"),
            dnf: Some("neovim"),
            pacman: Some("neovim"),
        },
        script: None,
        url: Some("https://neovim.io"),
    },
    Tool {
        id: "claude",
        name: "Claude Code",
        why: "The Claude line on the status bar, and plugin updates.",
        need: Need::Optional,
        binary: "claude",
        packages: Packages::NONE,
        script: Some("curl -fsSL https://claude.ai/install.sh | bash"),
        url: Some("https://docs.claude.com/en/docs/claude-code/setup"),
    },
];

/// A Claude Code plugin worth having next to OFA, from a marketplace repository.
pub(crate) struct Recommended {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) why: &'static str,
    /// `plugin@marketplace`, as `claude plugin list` names it.
    plugin: &'static str,
    /// `owner/repository` of the marketplace.
    repo: &'static str,
    url: &'static str,
}

pub(crate) const RECOMMENDED: &[Recommended] = &[
    Recommended {
        id: "plugin-e2e-dashboard",
        name: "e2e-dashboard (plugin)",
        why: "A dashboard for end-to-end test runs, history and triage.",
        plugin: "e2e-dashboard@e2e-dashboard",
        repo: "thangvofastboy/e2e-dashboard",
        url: "https://github.com/thangvofastboy/e2e-dashboard",
    },
    Recommended {
        id: "plugin-tutien",
        name: "tutien (plugin)",
        why: "The Tu tiên progress panel for Claude Code.",
        plugin: "tutien@tutien",
        repo: "thangvofastboy/tutien",
        url: "https://github.com/thangvofastboy/tutien",
    },
    Recommended {
        id: "plugin-terminal-polish",
        name: "terminal-polish (plugin)",
        why: "Reviewer and tester agents and desktop notifications.",
        plugin: "terminal-polish@claude-mods",
        repo: "thangvofastboy/claude-mods",
        url: "https://github.com/thangvofastboy/claude-mods",
    },
    Recommended {
        id: "plugin-profile-swap",
        name: "profile-swap (plugin)",
        why: "Switches between Claude accounts; OFA lists its profiles and their usage.",
        plugin: "profile-swap@claude-swap",
        repo: "thangvofastboy/claude-swap",
        url: "https://github.com/thangvofastboy/claude-swap",
    },
];

/// The recommended plugins that `installed` (`claude plugin list` ids) lacks.
/// The command adds the marketplace, then installs; a marketplace that is
/// already added makes the first step complain, so the steps are not chained.
/// With no `claude` there is nothing to run, so only the page is offered.
pub(crate) fn missing_plugins(installed: &[String], claude: bool) -> Vec<Missing> {
    RECOMMENDED
        .iter()
        .filter(|plugin| !installed.iter().any(|id| id == plugin.plugin))
        .map(|plugin| Missing {
            id: plugin.id,
            name: plugin.name,
            why: plugin.why,
            need: Need::Optional,
            command: claude.then(|| {
                format!(
                    "claude plugin marketplace add {}; claude plugin install {}",
                    plugin.repo, plugin.plugin
                )
            }),
            url: Some(plugin.url),
        })
        .collect()
}

/// A tool that is not on `PATH`, with how to get it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Missing {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) why: &'static str,
    pub(crate) need: Need,
    /// Typed into a terminal by the install button; `None` when the machine
    /// has no way to install it by command.
    pub(crate) command: Option<String>,
    pub(crate) url: Option<&'static str>,
}

/// The tools of [`TOOLS`] that `path` does not provide.
pub(crate) fn missing(path: &OsStr) -> Vec<Missing> {
    let manager = Manager::ALL
        .into_iter()
        .find(|manager| on_path(manager.binary(), path));
    let curl = on_path("curl", path);
    TOOLS
        .iter()
        .filter(|tool| !on_path(tool.binary, path))
        .map(|tool| Missing {
            id: tool.id,
            name: tool.name,
            why: tool.why,
            need: tool.need,
            command: command(tool, manager, curl),
            url: tool.url,
        })
        .collect()
}

/// A package-manager command when the machine has a manager that carries the
/// tool, else the tool's own installer when `curl` is there to run it.
fn command(tool: &Tool, manager: Option<Manager>, curl: bool) -> Option<String> {
    manager
        .and_then(|manager| {
            tool.packages
                .of(manager)
                .map(|package| manager.command(package))
        })
        .or_else(|| tool.script.filter(|_| curl).map(str::to_owned))
}

pub(crate) fn on_path(binary: &str, path: &OsStr) -> bool {
    std::env::split_paths(path).any(|dir| is_program(&dir, binary))
}

fn is_program(dir: &Path, binary: &str) -> bool {
    let mut file: PathBuf = dir.join(binary);
    if cfg!(windows) {
        file.set_extension("exe");
    }
    let Ok(metadata) = file.metadata() else {
        return false;
    };
    metadata.is_file() && is_executable(&metadata)
}

#[cfg(unix)]
fn is_executable(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &std::fs::Metadata) -> bool {
    true
}
