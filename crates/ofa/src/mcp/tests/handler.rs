use super::*;
use crate::cli::control::PrCommand;

#[test]
fn off_it_lists_nothing_says_how_to_turn_it_on_and_runs_nothing() {
    let (mut handler, ran) = ofa(false, done);
    assert!(handler.tools().is_empty());
    assert!(
        handler
            .instructions()
            .unwrap()
            .contains("Settings > General")
    );
    let result = handler.call(call("status", json!({}))).unwrap();
    assert!(result.is_error);
    assert!(
        text(&result).contains("MCP server is off"),
        "{}",
        text(&result)
    );
    assert!(ran.borrow().is_empty());
    // A name with no tool is still a protocol error, on or off.
    assert_eq!(handler.call(call("nope", json!({}))), Err(UnknownTool));
}

#[test]
fn on_it_lists_every_tool_and_runs_a_call_relayed_in_its_window() {
    let (mut handler, ran) = ofa(true, done);
    assert_eq!(handler.tools().len(), tools::all().count());
    assert!(handler.instructions().unwrap().contains("checkpoint"));
    crate::control::relay_as(None);
    let result = handler
        .call(call("pr_status", json!({ "window": 7 })))
        .unwrap();
    assert!(!result.is_error);
    assert_eq!(text(&result), "done");
    assert_eq!(structured(&result), json!({ "message": "done" }));
    assert_eq!(
        ran.borrow().as_slice(),
        [(ControlCommand::Pr(PrCommand::Status), Some(7))]
    );
    assert_eq!(
        crate::control::relay(),
        Some(Via::Mcp {
            client: Some("Test Client".into())
        })
    );
    crate::control::relay_as(None);
}

#[test]
fn arguments_the_tool_refuses_never_reach_the_app() {
    let (mut handler, ran) = ofa(true, done);
    for arguments in [
        json!({ "window": -1 }),
        json!({ "window": "front" }),
        json!({ "extra": true }),
    ] {
        let result = handler.call(call("status", arguments.clone())).unwrap();
        assert!(result.is_error, "{arguments}");
        assert!(text(&result).starts_with("refused: "), "{}", text(&result));
    }
    assert!(ran.borrow().is_empty());
}

#[test]
fn a_failure_carries_the_clis_code_and_message() {
    let unavailable = || {
        Err(crate::Error::ControlUnavailable {
            path: "/tmp/ofa.sock".into(),
            source: io::Error::from(io::ErrorKind::NotFound),
        })
    };
    let (mut handler, _) = ofa(true, unavailable);
    let result = handler.call(call("status", json!({}))).unwrap();
    assert!(result.is_error);
    assert!(
        text(&result).starts_with("not_running: "),
        "{}",
        text(&result)
    );
    assert_eq!(structured(&result)["error"]["code"], "not_running");
}

#[test]
fn lists_are_wrapped_in_an_object() {
    let list = || Output::data("a\nb", &json!(["a", "b"]));
    let (mut handler, _) = ofa(true, list);
    let result = handler.call(call("tab_list", json!({}))).unwrap();
    assert_eq!(structured(&result), json!({ "result": ["a", "b"] }));
    assert!(!result.is_error);
}
