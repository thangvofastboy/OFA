//! Extensions Settings lists and manages: Herdr's plugins, Claude Code's
//! plugins, skills, agents, and MCP servers. Reads come from each tool's own
//! command or its files under `~/.claude`; writes go through the same
//! commands, never by editing their files. Every call runs on a worker, and
//! installs or removals are asked for in the UI first.

mod cli;
mod files;
mod ops;
mod parse;
#[cfg(test)]
mod tests;

pub(crate) use cli::{ConfigEnv, Place};
pub(crate) use files::skills_in;
pub(crate) use ops::{Op, apply};
pub(crate) use parse::{parse_claude_plugins, parse_herdr_plugins, parse_mcp_list};

/// A plugin one of the tools reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Plugin {
    /// The id the tool's own command takes.
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) description: String,
    pub(crate) enabled: bool,
}

/// A skill or an agent: a file under `~/.claude` with its front matter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) description: String,
}

/// An MCP server `claude mcp list` reports, and whether it answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Server {
    pub(crate) name: String,
    pub(crate) target: String,
    pub(crate) status: ServerStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ServerStatus {
    Connected,
    NeedsAuth,
    Failed,
    Unknown,
}

/// Everything the page shows, as read at one time. A tool that cannot be read
/// leaves its list empty and its failure in `errors`, so the others still show.
#[derive(Clone, Debug, Default)]
pub(crate) struct Snapshot {
    pub(crate) agents: Vec<Entry>,
    pub(crate) claude_plugins: Vec<Plugin>,
    pub(crate) errors: Vec<String>,
    pub(crate) herdr_plugins: Vec<Plugin>,
    pub(crate) mcp: Vec<Server>,
    pub(crate) skills: Vec<Entry>,
}

/// Reads every list. Blocks on the tools' commands, so run it on a worker.
pub(crate) fn load() -> Snapshot {
    let mut snapshot = Snapshot::default();
    let mut note = |result: Result<(), Error>, what: &str| {
        if let Err(error) = result {
            snapshot.errors.push(format!("{what}: {error}"));
        }
    };
    note(
        cli::run("herdr", &["plugin", "list", "--json"]).map(|text| {
            snapshot.herdr_plugins = parse_herdr_plugins(&text);
        }),
        "Herdr plugins",
    );
    note(
        cli::run("claude", &["plugin", "list", "--json"]).map(|text| {
            snapshot.claude_plugins = parse_claude_plugins(&text);
        }),
        "Claude plugins",
    );
    note(
        cli::run("claude", &["mcp", "list"]).map(|text| {
            snapshot.mcp = parse_mcp_list(&text);
        }),
        "MCP servers",
    );
    snapshot.skills = files::skills();
    snapshot.agents = files::agents();
    snapshot
}

/// What `claude mcp list` prints when run in `at`, so its project and local
/// scopes are those of the folder and config it names. Blocks on the
/// command, and may start a project's servers: run it on a worker, and only
/// when the user asks.
#[expect(
    dead_code,
    reason = "the Claude session drawer runs it on Refresh, in the next change"
)]
pub(crate) fn mcp_list_text_at(at: Place<'_>) -> Result<String, Error> {
    cli::run_at("claude", &["mcp", "list"], at)
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} is not on this machine")]
    Missing(&'static str),
    #[error("{program} did not answer in time")]
    Timeout { program: &'static str },
    #[error("{program} failed (exit {code}): {detail}")]
    Failed {
        program: &'static str,
        code: i32,
        /// The last line the tool printed on stderr, bounded.
        detail: String,
    },
    #[error("could not run {program}: {source}")]
    Spawn {
        program: &'static str,
        #[source]
        source: std::io::Error,
    },
    #[error("{0} is not a name the tool accepts")]
    BadName(String),
    #[error("could not read {path}: {source}")]
    Read {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
}
