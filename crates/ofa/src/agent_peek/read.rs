//! The screen of one pane, focused or not.
use super::{Error, Malformed, Peek, Result, call, clip::clip};
use serde_json::json;
use std::{path::Path, time::Instant};

/// What `pane_id` shows now. Reading moves neither focus nor scroll. No
/// `lines`: that is exactly the viewport, and asking past it pulls history out
/// of an idle agent. Blocking, so never on the UI thread.
#[cfg_attr(not(all(test, unix)), allow(dead_code))] // T2/T3 read previews.
pub(crate) fn read(api_socket: &Path, pane_id: &str, deadline: Instant) -> Result<Peek> {
    let params = json!({ "pane_id": pane_id, "source": "visible", "format": "text" });
    let result = call(api_socket, "pane.read", params, deadline)?;
    let text = result["read"]["text"]
        .as_str()
        .ok_or(Error::Decode(Malformed::NoText))?;
    Ok(clip(text))
}
