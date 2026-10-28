//! The language server's richer help in a code tab: documentation on
//! hover, references, a rename across files, the signature of a call, and
//! code actions, from a fake server on the far side of two pipes.
use super::editing::{open, primary};
use super::*;
use crate::lsp::transport;
use serde_json::{Value, json};
use std::io::BufReader;
use std::time::Duration;

fn range(line: u64, start: u64, end: u64) -> Value {
    json!({"start": {"line": line, "character": start}, "end": {"line": line, "character": end}})
}

fn serve(input: std::io::PipeReader, mut output: std::io::PipeWriter, other: String) {
    let mut input = BufReader::new(input);
    while let Ok(Some(message)) = transport::read(&mut input) {
        let id = message.get("id").cloned();
        let method = message["method"].as_str().unwrap_or_default().to_owned();
        let uri = message["params"]["textDocument"]["uri"].clone();
        let result = match method.as_str() {
            "initialize" => json!({"capabilities": {"positionEncoding": "utf-8"}}),
            "textDocument/hover" => {
                json!({"contents": {"kind": "markdown", "value": "```rust\nfn total() -> u32\n```\nAdds it up."}})
            }
            "textDocument/references" => json!([
                {"uri": uri, "range": range(0, 3, 8)},
                {"uri": other, "range": range(1, 0, 5)}
            ]),
            "textDocument/rename" => json!({"changes": {
                uri.as_str().unwrap_or_default(): [{"range": range(0, 3, 8), "newText": "sum"}],
                other.as_str(): [{"range": range(1, 0, 5), "newText": "sum"}]
            }}),
            "textDocument/signatureHelp" => {
                json!({"signatures": [{"label": "total(a: u32, b: u32)",
                "parameters": [{"label": "a: u32"}, {"label": "b: u32"}]}], "activeParameter": 0})
            }
            "textDocument/codeAction" => json!([{"title": "Add a comment",
                "edit": {"changes": {uri.as_str().unwrap_or_default(): [{"range": range(0, 0, 0), "newText": "// hi\n"}]}}}]),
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

fn until(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    done: impl Fn(&HerdrWindow, &gpui::App) -> bool,
) {
    for _ in 0..500 {
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.poll_lsp(window, cx);
                view.focus_symbol_renames(window, cx);
            })
        });
        cx.run_until_parked();
        if view.read_with(cx, |view, cx| done(view, cx)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the server never answered");
}

#[gpui::test]
fn hover_references_rename_signature_and_actions(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    let other = dir.path().join("other.rs");
    std::fs::write(&path, "fn total() {}\n").unwrap();
    std::fs::write(&other, "// use\ntotal();\n").unwrap();
    let other_uri = url::Url::from_file_path(&other).unwrap().to_string();
    let (view, editor, cx) = open(&path, cx);
    let id = view.read_with(cx, |view, _| *view.code_views.keys().next().unwrap());
    let (input, output) =
        cx.update(|_, cx| view.update(cx, |view, _| view.serve_over_pipes(id, &path)));
    let server = std::thread::spawn(move || serve(input, output, other_uri));
    until(&view, cx, |view, cx| {
        view.code_views[&id]
            .editor
            .read(cx)
            .text()
            .contains("total")
    });

    // Resting on `total` shows its documentation.
    draw(cx);
    let code = cx.debug_bounds("code-editor").unwrap();
    let word = gpui::point(code.left() + gpui::px(70.), code.top() + gpui::px(6.));
    cx.simulate_mouse_move(word, None, gpui::Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(600));
    until(&view, cx, |_, _| true);
    until(&view, cx, |view, cx| {
        view.code_views[&id].editor.read(cx).hover_text().is_some()
    });
    let hover = editor.read_with(cx, |editor, _| editor.hover_text().unwrap());
    assert_eq!(hover, "fn total() -> u32\nAdds it up.");

    // Shift-F12 lists both places.
    cx.update(|_, cx| editor.update(cx, |editor, cx| editor.go_to(1, cx)));
    cx.simulate_keystrokes("right right right right shift-f12");
    until(&view, cx, |view, _| {
        view.code_views[&id].references.is_some()
    });
    view.read_with(cx, |view, _| {
        let found = &view.code_views[&id].references.as_ref().unwrap().found;
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].preview, "total();");
    });

    // F2 renames in this tab and in the file no tab shows.
    cx.simulate_keystrokes("f2");
    until(&view, cx, |view, _| view.code_views[&id].renaming.is_some());
    cx.simulate_input("sum");
    cx.simulate_keystrokes("enter");
    until(&view, cx, |view, cx| {
        view.code_views[&id].editor.read(cx).text().contains("sum")
    });
    for _ in 0..200 {
        if std::fs::read_to_string(&other).unwrap().contains("sum") {
            break;
        }
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "// use\nsum();\n");

    // Typing an opening bracket shows the signature, with `a` active.
    cx.simulate_keystrokes("end");
    cx.simulate_input("(");
    until(&view, cx, |view, cx| {
        view.code_views[&id].editor.read(cx).signature().is_some()
    });
    editor.read_with(cx, |editor, _| {
        let signature = editor.signature().unwrap();
        assert_eq!(
            &signature.label[signature.active.clone().unwrap()],
            "a: u32"
        );
    });

    // Cmd-. or Ctrl-. offers the action; Enter takes it.
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes(&primary("."));
    until(&view, cx, |view, cx| {
        view.code_views[&id].editor.read(cx).choosing_action()
    });
    cx.simulate_keystrokes("enter");
    until(&view, cx, |view, cx| {
        view.code_views[&id]
            .editor
            .read(cx)
            .text()
            .starts_with("// hi")
    });

    drop(view);
    drop(server);
}
