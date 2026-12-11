#![allow(clippy::unwrap_used)]

use super::*;
use crate::cli::control::McpClient;
use crate::mcp::server::serve_stdio;
use crate::mcp::setup::{Shell, snippet_for};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::io::{self, BufReader};
use std::path::Path;

struct StubHandler {
    on: bool,
    seen_clients: Vec<Option<String>>,
}

impl Handler for StubHandler {
    fn instructions(&mut self) -> Option<String> {
        Some(if self.on { ON } else { OFF }.into())
    }

    fn tools(&mut self) -> Vec<Tool> {
        if self.on {
            tools::all().map(tools::Spec::tool).collect()
        } else {
            Vec::new()
        }
    }

    fn call(&mut self, call: Call) -> Result<ToolResult, UnknownTool> {
        tools::find(&call.name).ok_or(UnknownTool)?;
        if !self.on {
            return Ok(failure(&Error::Off.into()));
        }
        self.seen_clients.push(call.client.map(|c| c.name));
        Ok(ToolResult::structured(
            "ok",
            Map::from_iter([("tool".into(), json!(call.name))]),
        ))
    }
}

use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct BufferWriter(Arc<Mutex<Vec<u8>>>);

impl io::Write for BufferWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn exchange(lines: &str, on: bool) -> Vec<Value> {
    let reader = BufReader::new(io::Cursor::new(lines.as_bytes().to_vec()));
    let writer = BufferWriter::default();
    let handler = StubHandler {
        on,
        seen_clients: Vec::new(),
    };
    serve_stdio(ServerInfo::ofa(), reader, writer.clone(), handler).unwrap();
    let bytes = writer.0.lock().unwrap().clone();
    String::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect()
}

#[test]
fn initialize_ping_tools_list_and_feature_off_behave_as_specified() {
    let script = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"Claude"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"status","arguments":{}}}"#,
        "\n",
    );
    let replies = exchange(script, false);
    assert_eq!(replies[0]["result"], json!({}));
    assert_eq!(replies[1]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(replies[1]["result"]["instructions"], OFF);
    assert_eq!(replies[2]["result"]["tools"], json!([]));
    assert_eq!(replies[3]["result"]["isError"], true);

    let on_replies = exchange(script, true);
    assert_eq!(on_replies[1]["result"]["instructions"], ON);
    assert!(
        !on_replies[2]["result"]["tools"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(on_replies[3]["result"]["isError"].as_bool(), None);
}

#[test]
fn unknown_tool_and_oversized_line_return_jsonrpc_errors() {
    let huge = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"pad\":\"{}\"}}\n",
        "x".repeat(MAX_MESSAGE + 32)
    );
    let replies = exchange(
        &format!(
            "{}{}",
            huge,
            r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"9999-01-01"}}"#,
        ),
        true,
    );
    assert_eq!(replies[0]["error"]["code"], jsonrpc::INVALID_REQUEST);
    assert_eq!(
        replies[1]["result"]["protocolVersion"],
        PROTOCOL_VERSIONS[0]
    );

    let unknown = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"no_such_tool"}}"#,
        "\n",
    );
    let unknown_replies = exchange(unknown, true);
    assert_eq!(unknown_replies[1]["error"]["code"], jsonrpc::INVALID_PARAMS);
}

#[test]
fn all_tools_have_unique_names_closed_schemas_and_reject_extra_args() {
    let mut names = HashSet::new();
    for spec in tools::all() {
        assert!(names.insert(spec.name), "duplicate tool {}", spec.name);
        let schema = spec.tool().input_schema;
        assert_eq!(schema["additionalProperties"], false, "{}", spec.name);
    }
    let spec = tools::find("status").unwrap();
    let mut args = Arguments::new(Map::from_iter([("bogus".into(), json!(1))]));
    let _ = (spec.build)(&mut args).unwrap();
    assert!(matches!(args.finish(), Err(Error::Unknown { .. })));
}

#[test]
fn snippets_cover_every_client_on_posix_and_windows() {
    let exe = Path::new("/Applications/OFA.app/Contents/MacOS/ofa");
    for client in McpClient::ALL {
        let posix = snippet_for(*client, exe, Shell::Posix);
        let win = snippet_for(*client, exe, Shell::Windows);
        assert!(!posix.is_empty());
        assert!(!win.is_empty());
        assert!(posix.contains("mcp"));
    }
}
