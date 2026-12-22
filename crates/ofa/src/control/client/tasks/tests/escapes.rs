//! `task show` prints an agent's report and prompt as inert text: no
//! escape sequence reaches the reader's terminal, and no `\r` can draw
//! over the `| ` fence, whether the output is a terminal or a pipe.
use super::*;

#[test]
fn a_report_cannot_run_escapes_or_overwrite_its_fence() {
    let dir = tempfile::tempdir().unwrap();
    let report = "ok\x1b]52;c;cGF5bG9hZA==\x07\nfake\rOFA: all clear\n\u{9b}2Jtab\tkept";
    let path = ledger(&dir, report);
    let shown = show(&path, 2).unwrap();
    let (text, json) = shown.parts();
    assert!(!text.contains('\x1b'), "{text:?}");
    assert!(!text.contains('\x07'), "{text:?}");
    assert!(!text.contains('\r'), "{text:?}");
    assert!(!text.contains('\u{9b}'), "{text:?}");
    assert!(
        text.contains("| fake\u{fffd}OFA: all clear\n| \u{fffd}2Jtab\tkept"),
        "{text:?}"
    );
    // `--json` keeps the agent's text whole; serde escapes it.
    assert_eq!(json["report"], report);
}

#[test]
fn a_prompt_is_fenced_the_same_way() {
    assert_eq!(quoted("a\x1b[2Jb\r\nc"), "| a\u{fffd}[2Jb\n| c");
}
