//! The MCP servers a session is configured with, from Claude Code's three
//! config scopes, and their status from `claude mcp list` once the user asks
//! for it. Only each server's name and transport are taken: the parsers'
//! types have no field for `env`, `headers`, `args`, a URL's value or any
//! account field, so those are skipped by the JSON reader and never held,
//! as they may carry secrets.
use super::{Error, Result, locate::ConfigDir};
use crate::extensions::{Place, Server, ServerStatus};
use serde::{Deserialize, de::IgnoredAny};
use std::{collections::BTreeMap, io::Read, path::Path};

/// The largest config file parsed. A larger one is refused, not cut. Claude
/// Code's state file grows with every project it has opened (280 KiB here),
/// and only names are kept from it, so the bound is generous.
const MAX_FILE: u64 = 8 * 1024 * 1024;
/// The most servers taken from one scope.
const MAX_SERVERS: usize = 256;
/// The longest server name kept, in characters.
const MAX_NAME: usize = 128;

/// Where a server is configured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Only in `claude mcp list`: a plugin's or a claude.ai connector.
    Live,
    /// The state file's entry for this folder.
    Local,
    /// `<repo>/.mcp.json`.
    Project,
    /// The state file's top-level servers.
    User,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Transport {
    Http,
    Sse,
    Stdio,
    Unknown,
}

/// A server row: config, and the status a refresh found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Connector {
    pub(crate) name: String,
    pub(crate) scope: Scope,
    /// `None` until `claude mcp list` has run, or when it did not list it.
    pub(crate) status: Option<ServerStatus>,
    pub(crate) transport: Transport,
}

#[derive(Deserialize)]
struct ServerConfig {
    command: Option<IgnoredAny>,
    #[serde(rename = "type")]
    kind: Option<String>,
    url: Option<IgnoredAny>,
}

impl ServerConfig {
    fn transport(&self) -> Transport {
        match self.kind.as_deref() {
            Some("stdio") => Transport::Stdio,
            Some("http" | "streamable-http") => Transport::Http,
            Some("sse") => Transport::Sse,
            Some(_) => Transport::Unknown,
            None if self.command.is_some() => Transport::Stdio,
            None if self.url.is_some() => Transport::Http,
            None => Transport::Unknown,
        }
    }
}

#[derive(Deserialize)]
struct Servers {
    #[serde(default, rename = "mcpServers")]
    servers: BTreeMap<String, ServerConfig>,
}

#[derive(Deserialize)]
struct State {
    #[serde(default, rename = "mcpServers")]
    servers: BTreeMap<String, ServerConfig>,
    #[serde(default)]
    projects: BTreeMap<String, Servers>,
}

fn rows(servers: BTreeMap<String, ServerConfig>, scope: Scope) -> Vec<Connector> {
    servers
        .into_iter()
        .take(MAX_SERVERS)
        .map(|(name, config)| Connector {
            name: clean(&name),
            scope,
            status: None,
            transport: config.transport(),
        })
        .collect()
}

/// A name without control characters, cut to [`MAX_NAME`] characters.
fn clean(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect()
}

/// The user scope and `cwd`'s local scope from Claude Code's state file.
pub(crate) fn parse_state(bytes: &[u8], cwd: &str) -> serde_json::Result<Vec<Connector>> {
    let mut state: State = serde_json::from_slice(bytes)?;
    let mut connectors = rows(state.servers, Scope::User);
    if let Some(local) = state.projects.remove(cwd) {
        connectors.extend(rows(local.servers, Scope::Local));
    }
    Ok(connectors)
}

/// The project scope from a `.mcp.json`.
pub(crate) fn parse_project(bytes: &[u8]) -> serde_json::Result<Vec<Connector>> {
    let project: Servers = serde_json::from_slice(bytes)?;
    Ok(rows(project.servers, Scope::Project))
}

/// `path`'s bytes, or `None` when there is no such file. Refuses a file over
/// [`MAX_FILE`] rather than parsing part of it.
fn read_bounded(path: &Path) -> Result<Option<Vec<u8>>> {
    let read = |source| Error::Read {
        path: path.to_owned(),
        source,
    };
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(read(error)),
    };
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(read)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(Error::TooLarge {
            path: path.to_owned(),
            limit: MAX_FILE,
        });
    }
    Ok(Some(bytes))
}

/// The configured servers of a session, and why any scope is missing.
#[derive(Debug, Default)]
pub(crate) struct Configured {
    pub(crate) connectors: Vec<Connector>,
    /// A config file that exists and could not be read or understood. Its
    /// scope's rows are left out; the other scopes' still show.
    pub(crate) notes: Vec<Error>,
}

/// The configured servers of a session in `cwd`: the user and local scopes
/// from `state` (the config folder's state file), then the project scope
/// from `repo`'s `.mcp.json`. Missing files add nothing.
pub(crate) fn configured(state: &Path, repo: Option<&Path>, cwd: &str) -> Configured {
    let mut configured = Configured::default();
    let mut add = |rows: Result<Vec<Connector>>| match rows {
        Ok(rows) => configured.connectors.extend(rows),
        Err(error) => configured.notes.push(error),
    };
    add(scope(state, |bytes| parse_state(bytes, cwd)));
    if let Some(repo) = repo {
        add(scope(&repo.join(".mcp.json"), parse_project));
    }
    configured
}

/// One scope's rows from `path`: none when it does not exist.
fn scope(
    path: &Path,
    parse: impl FnOnce(&[u8]) -> serde_json::Result<Vec<Connector>>,
) -> Result<Vec<Connector>> {
    let Some(bytes) = read_bounded(path)? else {
        return Ok(Vec::new());
    };
    parse(&bytes).map_err(|source| Error::Parse {
        path: path.to_owned(),
        source,
    })
}

/// `configured` with the status `live` reports for each name, then every
/// server only `live` lists. A name configured in two scopes takes the
/// status on both rows.
pub(crate) fn merge(mut configured: Vec<Connector>, live: &[Server]) -> Vec<Connector> {
    for connector in &mut configured {
        connector.status = live
            .iter()
            .find(|server| server.name == connector.name)
            .map(|server| server.status);
    }
    let extra: Vec<Connector> = live
        .iter()
        .filter(|server| {
            !configured
                .iter()
                .any(|connector| connector.name == server.name)
        })
        .take(MAX_SERVERS)
        .map(|server| Connector {
            name: clean(&server.name),
            scope: Scope::Live,
            status: Some(server.status),
            transport: Transport::Unknown,
        })
        .collect();
    configured.extend(extra);
    configured
}

/// The servers `claude mcp list` reports for a session in `cwd` under
/// `config`. `run` runs the command where it is told to, and returns what it
/// printed: `extensions::mcp_list_text_at` outside tests.
pub(crate) fn live(
    config: &ConfigDir,
    cwd: &Path,
    run: impl FnOnce(Place<'_>) -> std::result::Result<String, crate::extensions::Error>,
) -> Result<Vec<Server>> {
    let text = run(Place {
        config: config.env(),
        cwd: Some(cwd),
    })?;
    Ok(crate::extensions::parse_mcp_list(&text))
}
