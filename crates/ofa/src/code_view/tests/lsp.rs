//! A code tab with a language server: a fake one on the far side of two
//! pipes, answering as rust-analyzer would.
use super::editing::{open, primary};
use super::*;
use crate::lsp::transport;
use serde_json::{Value, json};
use std::io::BufReader;
use std::time::Duration;

fn range(line: u64, start: u64, end: u64) -> Value {
    json!({"start": {"line": line, "character": start}, "end": {"line": line, "character": end}})
}

/// Answers each message as a server would, until the client goes away.
fn serve(input: std::io::PipeReader, mut output: std::io::PipeWriter) {
    let mut input = BufReader::new(input);
    while let Ok(Some(message)) = transport::read(&mut input) {
        let id = message.get("id").cloned();
        let method = message["method"].as_str().unwrap_or_default().to_owned();
        let result = match method.as_str() {
            "initialize" => json!({"capabilities": {"positionEncoding": "utf-8",
                "documentFormattingProvider": true,
                "completionProvider": {"triggerCharacters": ["."]}}}),
            "textDocument/didOpen" => {
                let uri = &message["params"]["textDocument"]["uri"];
                transport::write(
                    &mut output,
                    &json!({"jsonrpc": "2.0",
                    "method": "textDocument/publishDiagnostics", "params": {"uri": uri,
                    "diagnostics": [{"range": range(1, 4, 9), "severity": 1,
                        "message": "cannot find value `value`"}]}}),
                )
                .unwrap();
                continue;
            }
            "textDocument/definition" => {
                let uri = &message["params"]["textDocument"]["uri"];
                json!({"uri": uri, "range": range(2, 3, 7)})
            }
            "textDocument/completion" => json!([
                {"label": "values", "sortText": "1", "detail": "fn values()",
                 "textEdit": {"range": range(1, 4, 6), "newText": "values()"}},
                {"label": "valid", "sortText": "2"}
            ]),
            "textDocument/formatting" => json!([{"range": range(0, 2, 4), "newText": " "}]),
            _ => continue,
        };
        let Some(id) = id else {
            continue;
        };
        transport::write(
            &mut output,
            &json!({"jsonrpc": "2.0", "id": id, "result": result}),
        )
        .unwrap();
    }
}

/// Window ticks until `done`, or a few seconds.
fn until(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    done: impl Fn(&HerdrWindow, &gpui::App) -> bool,
) {
    for _ in 0..500 {
        cx.update(|window, cx| view.update(cx, |view, cx| view.poll_lsp(window, cx)));
        cx.run_until_parked();
        if view.read_with(cx, |view, cx| done(view, cx)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the server never answered");
}

#[gpui::test]
fn a_language_server_marks_errors_jumps_completes_and_formats(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    std::fs::write(&path, "fn  main() {\n    va\n}\nfn target() {}\n").unwrap();
    let (view, editor, cx) = open(&path, cx);
    let id = view.read_with(cx, |view, _| *view.code_views.keys().next().unwrap());
    let (input, output) =
        cx.update(|_, cx| view.update(cx, |view, _| view.serve_over_pipes(id, &path)));
    let server = std::thread::spawn(move || serve(input, output));

    // Opened with the server, which reports an error on line 2.
    until(&view, cx, |view, cx| {
        !view.code_views[&id]
            .editor
            .read(cx)
            .diagnostics()
            .is_empty()
    });
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.diagnostics()[0].range, 17..19, "clamped to the line");
        assert_eq!(editor.diagnostic_summary().as_deref(), Some("1 error"));
    });

    // F12 goes to where the server says the definition is.
    cx.simulate_keystrokes("f12");
    until(&view, cx, |view, cx| {
        view.code_views[&id].editor.read(cx).caret_line() == 3
    });

    // Ctrl-Space lists completions at the caret; Enter takes the first.
    cx.update(|_, cx| editor.update(cx, |editor, cx| editor.go_to(2, cx)));
    cx.simulate_keystrokes("end ctrl-space");
    until(&view, cx, |view, cx| {
        view.code_views[&id].editor.read(cx).completing()
    });
    draw(cx);
    assert!(cx.debug_bounds("code-completions").is_some());
    cx.simulate_keystrokes("enter");
    editor.read_with(cx, |editor, _| {
        assert!(editor.text().contains("    values()\n"))
    });

    // Format on save formats first, then writes the file.
    cx.update(|_, cx| view.update(cx, |view, _| view.config.code.format_on_save = true));
    draw(cx);
    cx.simulate_keystrokes(&primary("s"));
    until(&view, cx, |view, cx| {
        !view.code_views[&id].editor.read(cx).is_dirty()
    });
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.starts_with("fn main() {\n    values()\n"), "{saved}");

    drop(view);
    drop(server);
}

#[gpui::test]
fn a_file_without_a_server_saves_at_once(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.txt");
    std::fs::write(&path, "a").unwrap();
    let (view, editor, cx) = open(&path, cx);
    cx.update(|_, cx| view.update(cx, |view, _| view.config.code.format_on_save = true));
    draw(cx);
    cx.simulate_input("b");
    cx.simulate_keystrokes(&primary("s"));
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| assert!(!editor.is_dirty()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "ba");
    // F12 and Ctrl-Space ask nothing of a server that is not there.
    cx.simulate_keystrokes("f12 ctrl-space");
    editor.read_with(cx, |editor, _| assert!(!editor.completing()));
}
