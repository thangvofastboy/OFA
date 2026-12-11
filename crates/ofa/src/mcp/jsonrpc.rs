//! JSON-RPC 2.0 as MCP uses it: one object per line, request IDs that are
//! integers or strings and never null, and no batches.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::borrow::Cow;

// keep-sorted start
pub(super) const INTERNAL_ERROR: i64 = -32603;
pub(super) const INVALID_PARAMS: i64 = -32602;
pub(super) const INVALID_REQUEST: i64 = -32600;
pub(super) const METHOD_NOT_FOUND: i64 = -32601;
pub(super) const PARSE_ERROR: i64 = -32700;
/// Implementation-defined: too many requests wait for the one running.
pub(super) const SERVER_BUSY: i64 = -32000;
// keep-sorted end

/// The longest string ID, in bytes. Every answer echoes its ID, so a
/// bounded one keeps answers within [`super::MAX_MESSAGE`].
pub(super) const MAX_ID: usize = 128;

/// A request ID, echoed in its response.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Id {
    Number(i64),
    String(String),
}

#[derive(Debug, PartialEq)]
pub(super) struct Request {
    pub(super) id: Id,
    pub(super) method: String,
    pub(super) params: Option<Map<String, Value>>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Incoming {
    Request(Request),
    Notification {
        method: String,
        params: Option<Map<String, Value>>,
    },
    /// A response to a request of ours. This server sends none, so it is
    /// dropped.
    Response,
}

/// A JSON-RPC error: its code and the message the client reads.
#[derive(Debug, PartialEq)]
pub(super) struct Failure {
    pub(super) code: i64,
    pub(super) message: Cow<'static, str>,
}

impl Failure {
    pub(super) fn new(code: i64, message: impl Into<Cow<'static, str>>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// A message that cannot be served, and the error to answer it with.
#[derive(Debug, PartialEq)]
pub(super) struct Refusal {
    /// The ID, when one could be read; null in the answer otherwise.
    pub(super) id: Option<Id>,
    pub(super) failure: Failure,
}

impl Refusal {
    fn new(id: Option<Id>, code: i64, message: &'static str) -> Self {
        Self {
            id,
            failure: Failure::new(code, message),
        }
    }
}

/// Reads one line's message.
pub(super) fn decode(line: &[u8]) -> Result<Incoming, Refusal> {
    let value: Value =
        serde_json::from_slice(line).map_err(|_| Refusal::new(None, PARSE_ERROR, "Parse error"))?;
    let Value::Object(mut object) = value else {
        let message = if value.is_array() {
            "Batches are not supported"
        } else {
            "A message must be a JSON object"
        };
        return Err(Refusal::new(None, INVALID_REQUEST, message));
    };
    let id = match object.remove("id") {
        None => None,
        Some(value) => Some(serde_json::from_value::<Id>(value).map_err(|_| {
            Refusal::new(
                None,
                INVALID_REQUEST,
                "The id must be an integer or a string",
            )
        })?),
    };
    if matches!(&id, Some(Id::String(id)) if id.len() > MAX_ID) {
        return Err(Refusal::new(None, INVALID_REQUEST, "The id is too long"));
    }
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err(Refusal::new(id, INVALID_REQUEST, "jsonrpc must be \"2.0\""));
    }
    let Some(method) = object.remove("method") else {
        if id.is_some() && (object.contains_key("result") || object.contains_key("error")) {
            return Ok(Incoming::Response);
        }
        return Err(Refusal::new(
            id,
            INVALID_REQUEST,
            "A request needs a method",
        ));
    };
    let Value::String(method) = method else {
        return Err(Refusal::new(
            id,
            INVALID_REQUEST,
            "The method must be a string",
        ));
    };
    let params = match object.remove("params") {
        None => None,
        Some(Value::Object(params)) => Some(params),
        Some(_) => return Err(Refusal::new(id, INVALID_PARAMS, "params must be an object")),
    };
    Ok(match id {
        Some(id) => Incoming::Request(Request { id, method, params }),
        None => Incoming::Notification { method, params },
    })
}

pub(super) fn result(id: &Id, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

pub(super) fn error(id: Option<&Id>, failure: &Failure) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": failure.code, "message": failure.message } })
}

impl From<&Refusal> for Value {
    fn from(refusal: &Refusal) -> Self {
        error(refusal.id.as_ref(), &refusal.failure)
    }
}
