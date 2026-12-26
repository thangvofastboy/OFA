use super::*;
use serde_json::json;

#[test]
fn only_the_visible_screen_is_asked_for() {
    let daemon = Daemon::replying(
        "{\"result\":{\"type\":\"pane_read\",\"read\":{\"text\":\"one  \\n\\ntwo\\n\",\"revision\":0}}}\n",
    );
    let peek = read(&daemon.socket(), "w1:p2", within(2000)).unwrap();
    assert_eq!(peek.rows, ["one", "two"]);
    let asked = daemon.asked();
    assert_eq!(asked["method"], "pane.read");
    // No `lines`: asking past the screen pulls history out of an idle agent.
    assert_eq!(
        asked["params"],
        json!({ "pane_id": "w1:p2", "source": "visible", "format": "text" })
    );
}

#[test]
fn a_reply_without_text_is_not_an_empty_screen() {
    let daemon = Daemon::replying("{\"result\":{\"read\":{\"text\":4}}}\n");
    let error = read(&daemon.socket(), "w1:p2", within(2000)).unwrap_err();
    assert!(
        matches!(error, Error::Decode(Malformed::NoText)),
        "{error:?}"
    );
    daemon.asked();
}
