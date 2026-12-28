//! What a process is, read from its names and command line only: the kinds
//! a closed pane's orphan must be to count as junk, the tools OFA starts,
//! and the never-list, which wins over both.
//!
//! Matching is lopsided on purpose. A never-list row keeps a process when
//! any of its names hits (the kernel's short name, argv0, the executable),
//! while a kind or a tool must match the command line exactly. Anything
//! unclear reads as no kind, which keeps the process.

use super::command::{Command, Needs, basename, words};

/// What an orphan of a closed pane was started as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    ChildClaude,
    DevServer,
    McpServer,
    TestRunner,
}

/// How far a never-list row protects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    /// The process and every process below it: a live session's work.
    Descendants,
    /// The process alone. `systemd --user` is the usual subreaper of
    /// every orphan, so as an ancestor it would protect them all.
    Itself,
}

/// The names a process goes by. Each is matched by its basename.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Names<'a> {
    pub(crate) argv0: &'a str,
    pub(crate) exe: Option<&'a str>,
    /// The kernel's name, at most 15 bytes on Linux and rewritten by some
    /// programs (Node's threads read `MainThread`), so only keep-rules
    /// read it.
    pub(crate) name: &'a str,
}

macro_rules! never {
    ($($pattern:literal => $reach:ident,)*) => {
        /// A trailing `*` matches any rest of the name.
        pub(crate) const NEVER: &[(&str, Reach)] = &[$(($pattern, Reach::$reach),)*];
    };
}

never! {
    // keep-sorted start
    "bash" => Itself,
    "brave*" => Itself,
    "chrome" => Itself,
    "chromium*" => Itself,
    "clion*" => Descendants,
    "code*" => Descendants,
    "codium*" => Descendants,
    "containerd*" => Itself,
    "csh" => Itself,
    "cursor*" => Descendants,
    "dash" => Itself,
    "dbus-*" => Itself,
    "docker" => Itself,
    "dockerd" => Itself,
    "elvish" => Itself,
    "emacs*" => Descendants,
    "firefox*" => Itself,
    "fish" => Itself,
    "foreman" => Descendants,
    "forever" => Descendants,
    "goland*" => Descendants,
    "google-chrome*" => Itself,
    "gpg-agent" => Itself,
    "herdr*" => Descendants,
    "idea*" => Descendants,
    "ksh" => Itself,
    "microsoft-edge*" => Itself,
    "mksh" => Itself,
    "nu" => Itself,
    "nvim" => Descendants,
    "ofa" => Descendants,
    "opera*" => Itself,
    "overmind" => Descendants,
    "phpstorm*" => Descendants,
    "pkexec" => Itself,
    "pm2" => Descendants,
    "PM2*" => Descendants,
    "podman" => Itself,
    "pwsh" => Itself,
    "pycharm*" => Descendants,
    "rider*" => Descendants,
    "rustrover*" => Descendants,
    "SCREEN" => Descendants,
    "screen*" => Descendants,
    "sh" => Itself,
    "ssh" => Itself,
    "ssh-agent" => Itself,
    "sshd*" => Descendants,
    "su" => Itself,
    "sudo" => Itself,
    "supervisord" => Descendants,
    "systemd*" => Itself,
    "tcsh" => Itself,
    "tmux*" => Descendants,
    "vim" => Descendants,
    "vivaldi*" => Itself,
    "webstorm*" => Descendants,
    "windsurf*" => Descendants,
    "xonsh" => Itself,
    "zed*" => Descendants,
    "zellij*" => Descendants,
    "zsh" => Itself,
    // keep-sorted end
}

macro_rules! kinds {
    ($($program:literal $needs:expr => $kind:ident,)*) => {
        /// Programs by the name they run as: argv0's basename, or the script
        /// or module an interpreter runs.
        const KINDS: &[(&str, Needs, Kind)] = &[$(($program, $needs, Kind::$kind),)*];
    };
}

use Needs::{Any, First, Flag};

kinds! {
    // keep-sorted start
    "air" Any => DevServer,
    "artisan" First(&["serve"]) => DevServer,
    "astro" Any => DevServer,
    "cargo" First(&["nextest", "test"]) => TestRunner,
    "cargo" First(&["watch"]) => DevServer,
    "cargo-nextest" Any => TestRunner,
    "claude" Any => ChildClaude,
    "cypress" Any => TestRunner,
    "esbuild" Flag(&["--serve", "--watch"]) => DevServer,
    "flask" First(&["run"]) => DevServer,
    "go" First(&["test"]) => TestRunner,
    "gunicorn" Any => DevServer,
    "http.server" Any => DevServer,
    "hugo" First(&["server", "serve"]) => DevServer,
    "jekyll" First(&["s", "serve", "server"]) => DevServer,
    "jest" Any => TestRunner,
    "manage.py" First(&["runserver"]) => DevServer,
    "mocha" Any => TestRunner,
    "next" Any => DevServer,
    "nodemon" Any => DevServer,
    "nuxi" Any => DevServer,
    "nuxt" Any => DevServer,
    "parcel" Any => DevServer,
    "playwright" Any => TestRunner,
    "puma" Any => DevServer,
    "pytest" Any => TestRunner,
    "rails" First(&["s", "server"]) => DevServer,
    "react-scripts" First(&["start"]) => DevServer,
    "trunk" First(&["serve"]) => DevServer,
    "ts-node-dev" Any => DevServer,
    "tsx" First(&["watch"]) => DevServer,
    "uvicorn" Any => DevServer,
    "vite" Any => DevServer,
    "vitest" Any => TestRunner,
    "webpack" Any => DevServer,
    "webpack-dev-server" Any => DevServer,
    // keep-sorted end
}

/// Helpers OFA's tools start, beyond the commands `lsp::servers` and
/// `dap::adapters` name.
const TOOL_HELPERS: &[&str] = &[
    // keep-sorted start
    "rust-analyzer-proc-macro-srv",
    "tsserver",
    "typingsInstaller",
    // keep-sorted end
];

/// The never-list row a process hits, by any of its names. When its names
/// hit rows of both reaches, protecting the descendants wins.
pub(crate) fn never(names: &Names<'_>) -> Option<Reach> {
    let candidates = [Some(names.argv0), names.exe, Some(names.name)];
    // A rewritten title is not a path: `PM2 v5.3.0: God Daemon (/home/…)`
    // has a `/` in it, so its first word is read whole as well.
    let title = names
        .argv0
        .split(' ')
        .next()
        .filter(|word| *word != names.argv0);
    let reaches: Vec<Reach> = candidates
        .into_iter()
        .flatten()
        .map(basename)
        .chain(title)
        .filter_map(|name| {
            NEVER
                .iter()
                .find(|(pattern, _)| matches_pattern(pattern, name))
                .map(|(_, reach)| *reach)
        })
        .collect();
    reaches
        .iter()
        .find(|reach| **reach == Reach::Descendants)
        .or(reaches.first())
        .copied()
}

/// Whether a process is a Herdr daemon, by any of its names.
pub(crate) fn is_herdr(names: &Names<'_>) -> bool {
    any_name(names, |name| name.starts_with("herdr"))
}

/// Whether a process is an OFA, by any of its names.
pub(crate) fn is_ofa(names: &Names<'_>) -> bool {
    any_name(names, |name| name == "ofa")
}

fn any_name(names: &Names<'_>, test: impl Fn(&str) -> bool) -> bool {
    [Some(names.argv0), names.exe, Some(names.name)]
        .into_iter()
        .flatten()
        .any(|name| test(basename(name)))
}

/// The kind a process is, or `None` for no kind or a never-list name.
pub(crate) fn kind(names: &Names<'_>, argv: &[String]) -> Option<Kind> {
    if never(names).is_some() {
        return None;
    }
    let words = words(argv)?;
    let command = Command::of(&words)?;
    if command.dev_script() || command.php_server() {
        return Some(Kind::DevServer);
    }
    if command.test_binary() {
        return Some(Kind::TestRunner);
    }
    if command.mcp_server() {
        return Some(Kind::McpServer);
    }
    if command.claude_code() {
        return Some(Kind::ChildClaude);
    }
    let program = command.program();
    KINDS
        .iter()
        .find(|(name, needs, _)| program.is(name) && program.needs(*needs))
        .map(|(_, _, kind)| *kind)
}

/// Whether a process is one of the tools OFA starts, or a known helper of
/// one. An interpreter alone never is: `python3 -m debugpy.adapter` is a
/// tool, the `python3` program it debugs is not.
pub(crate) fn ofa_tool(names: &Names<'_>, argv: &[String]) -> bool {
    if never(names).is_some() {
        return false;
    }
    let Some(words) = words(argv) else {
        return false;
    };
    let Some(program) = Command::of(&words).map(|command| command.program()) else {
        return false;
    };
    let mut started = crate::lsp::server_commands().chain(crate::dap::adapter_commands());
    TOOL_HELPERS.iter().any(|helper| program.is(helper))
        || started.any(|(command, args)| {
            let words: Vec<&str> = std::iter::once(command)
                .chain(args.iter().copied())
                .collect();
            Command::of(&words).is_some_and(|tool| program.is(tool.program().name))
        })
}

fn matches_pattern(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == pattern,
    }
}
