//! `ofa mcp`: OFA as a Model Context Protocol server over stdio. An MCP
//! client starts it; each tool call becomes the control-socket request the
//! matching `ofa` command sends, marked as relayed (`Via::Mcp`), so the app
//! applies the same targeting, bounds, and dialogs, and refuses it while
//! `[features] mcp` is off.

mod arguments;
mod error;
mod jsonrpc;
mod line;
mod proto_error;
mod server;
mod session;
mod setup;
mod tool;
mod tools;

use crate::cli::control::{ControlCommand, McpCommand};
#[cfg(unix)]
use crate::control::Via;
use crate::control::{Context, Output};
use arguments::Arguments;
pub(crate) use error::Error;
use std::{io, process::ExitCode};
use tool::{Call, Handler, Tool, ToolResult, UnknownTool};

/// The longest message either way, in bytes, newline excluded. Matches the
/// control socket's message bound.
pub(super) const MAX_MESSAGE: usize = 256 * 1024;

/// Protocol revisions this server speaks, newest first.
pub(super) const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];

/// The longest error text a tool returns.
const MAX_ERROR: usize = 4096;

const ON: &str = "OFA is the app this agent's terminals run in. These tools read and drive what only OFA shows or keeps: its windows and tabs, browser pages and the user's notes on them, worktrees, pull requests, repository lessons, and checkpoints. checkpoint_restore, fan_out, and teleport only open OFA's own dialog, where the user confirms.";
const OFF: &str = "OFA's MCP server is off, so it offers no tools. Turn on MCP server in OFA's Settings > General (`[features] mcp = true`) and reconnect to see the tools.";

/// Who the server is, as `initialize` reports it.
impl ServerInfo {
    fn ofa() -> Self {
        Self {
            name: "ofa".into(),
            title: Some("OFA".into()),
            version: crate::APP_VERSION.into(),
        }
    }
}

/// Who the server is, as `initialize` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ServerInfo {
    name: String,
    title: Option<String>,
    version: String,
}

/// Serves MCP on standard input and output until the client closes them.
pub(crate) fn serve() -> ExitCode {
    let handler = Ofa {
        enabled,
        run: crate::control::dispatch,
    };
    let input = io::BufReader::new(io::stdin());
    match server::serve_stdio(ServerInfo::ofa(), input, io::stdout(), handler) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Standard output belongs to the JSON-RPC stream.
            eprintln!("{}", crate::Error::from(Error::from(error)));
            ExitCode::from(crate::control::exit::REFUSED)
        }
    }
}

/// `ofa mcp ...` other than serving, as `dispatch` runs it.
pub(crate) fn command(command: McpCommand) -> crate::Result<Output> {
    match command {
        McpCommand::Serve => Err(Error::ServeOnly.into()),
        McpCommand::Config { client } => setup::config(client),
    }
}

/// Whether `[features] mcp` is on in config-gpui.toml right now.
fn enabled() -> bool {
    crate::config::Config::load_startup().is_ok_and(|config| config.features.mcp)
}

#[cfg(unix)]
struct RelayGuard;

#[cfg(unix)]
impl Drop for RelayGuard {
    fn drop(&mut self) {
        crate::control::relay_as(None);
    }
}

struct Ofa<E, R> {
    enabled: E,
    run: R,
}

impl<E, R> Handler for Ofa<E, R>
where
    E: FnMut() -> bool,
    R: FnMut(ControlCommand, &Context) -> crate::Result<Output>,
{
    fn instructions(&mut self) -> Option<String> {
        Some(if (self.enabled)() { ON } else { OFF }.into())
    }

    fn tools(&mut self) -> Vec<Tool> {
        if !(self.enabled)() {
            return Vec::new();
        }
        tools::all().map(tools::Spec::tool).collect()
    }

    fn call(&mut self, call: Call) -> Result<ToolResult, UnknownTool> {
        let spec = tools::find(&call.name).ok_or(UnknownTool)?;
        if !(self.enabled)() {
            return Ok(failure(&Error::Off.into()));
        }
        let mut arguments = Arguments::new(call.arguments);
        let parsed = arguments
            .number("window", 0..=u64::MAX)
            .and_then(|window| Ok((window, (spec.build)(&mut arguments)?)))
            .and_then(|parsed| arguments.finish().map(|()| parsed));
        let (window, command) = match parsed {
            Ok(parsed) => parsed,
            Err(error) => return Ok(failure(&error.into())),
        };
        #[cfg(unix)]
        let _guard = {
            crate::control::relay_as(Some(Via::Mcp {
                client: call.client.map(|client| client.name),
            }));
            RelayGuard
        };
        let context = Context { json: true, window };
        Ok(match (self.run)(command, &context) {
            Ok(output) => answer(&output),
            Err(error) => failure(&error),
        })
    }
}

fn answer(output: &Output) -> ToolResult {
    let (text, data, failed) = output.parts();
    let mut result = match data {
        serde_json::Value::Object(data) => ToolResult::structured(text, data.clone()),
        other => ToolResult::structured(
            text,
            serde_json::Map::from_iter([("result".into(), other.clone())]),
        ),
    };
    result.is_error = failed;
    result
}

fn failure(error: &crate::Error) -> ToolResult {
    let message = crate::notifications::safe_text(&error.to_string(), MAX_ERROR);
    let code = crate::control::error_code(error);
    let mut result = ToolResult::error(format!("{code}: {message}"));
    result.structured_content = Some(serde_json::Map::from_iter([(
        "error".into(),
        serde_json::json!({ "code": code, "message": message }),
    )]));
    result
}

#[cfg(test)]
mod tests;
