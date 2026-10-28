#![allow(clippy::unwrap_used)]
use super::*;

#[test]
fn positions_count_utf16_or_utf8_and_come_back() {
    // "đ" is two UTF-8 bytes and one UTF-16 unit; "𝄞" four and two.
    let text = "let đ = 1;\n𝄞x\n";
    let lines = Lines::new(text);
    let x = text.find('x').unwrap();
    assert_eq!(
        lines.position(x, Encoding::Utf16),
        json!({"line": 1, "character": 2})
    );
    assert_eq!(
        lines.position(x, Encoding::Utf8),
        json!({"line": 1, "character": 4})
    );
    for encoding in [Encoding::Utf16, Encoding::Utf8] {
        for offset in [0, 4, 6, x, text.len()] {
            let position = lines.position(offset, encoding);
            assert_eq!(lines.offset(&position, encoding), Some(offset), "{offset}");
        }
    }
    // Past a line's end is its end; past the last line is the text's end.
    let far = json!({"line": 0, "character": 99});
    assert_eq!(lines.offset(&far, Encoding::Utf16), Some(11));
    let below = json!({"line": 9, "character": 0});
    assert_eq!(lines.offset(&below, Encoding::Utf8), Some(text.len()));
    // Inside a character rounds down to its start.
    let inside = json!({"line": 0, "character": 5});
    assert_eq!(lines.offset(&inside, Encoding::Utf8), Some(4));
    assert_eq!(lines.offset(&json!({"line": -1}), Encoding::Utf8), None);
}

#[test]
fn the_server_picks_utf8_or_we_count_utf16() {
    let chose = json!({"capabilities": {"positionEncoding": "utf-8",
        "completionProvider": {"triggerCharacters": [".", ":", ""]}}});
    assert_eq!(encoding(&chose), Encoding::Utf8);
    assert_eq!(encoding(&json!({})), Encoding::Utf16);
    assert_eq!(trigger_characters(&chose), [".", ":"]);
}

#[test]
fn diagnostics_are_placed_and_worst_come_first() {
    let lines = Lines::new("fn main() {\n    x\n}\n");
    let params = json!({"uri": "file:///a.rs", "diagnostics": [
        {"range": {"start": {"line": 0, "character": 3}, "end": {"line": 0, "character": 7}},
         "severity": 2, "message": "unused"},
        {"range": {"start": {"line": 1, "character": 4}, "end": {"line": 1, "character": 5}},
         "message": "cannot find value `x`"},
        {"message": "no range"}
    ]});
    assert_eq!(diagnostics_uri(&params), Some("file:///a.rs"));
    let found = diagnostics(&params, &lines, Encoding::Utf16);
    assert_eq!(found.len(), 2);
    assert_eq!(
        found[0].severity,
        Severity::Error,
        "no severity is an error"
    );
    assert_eq!(found[0].range, 16..17);
    assert_eq!(found[1].range, 3..7);
    let long = json!({"diagnostics": [{"range": {"start": {"line": 0, "character": 0},
        "end": {"line": 0, "character": 1}}, "message": "x".repeat(MAX_TEXT + 10)}]});
    let message = &diagnostics(&long, &lines, Encoding::Utf8)[0].message;
    assert_eq!(
        message.chars().count(),
        MAX_TEXT + 1,
        "cut, with an ellipsis"
    );
}

#[test]
fn a_definition_is_a_location_or_a_link() {
    let root = if cfg!(windows) {
        "file:///C:/src"
    } else {
        "file:///src"
    };
    let location = json!({"uri": format!("{root}/lib.rs"),
        "range": {"start": {"line": 9, "character": 0}, "end": {"line": 9, "character": 1}}});
    let target = definition(&location).unwrap();
    assert!(target.path.ends_with("lib.rs"));
    assert_eq!(target.line, 10);
    let links = json!([{"targetUri": format!("{root}/b.rs"),
        "targetRange": {"start": {"line": 0, "character": 0}, "end": {"line": 5, "character": 0}},
        "targetSelectionRange": {"start": {"line": 2, "character": 0}, "end": {"line": 2, "character": 1}}}]);
    assert_eq!(definition(&links).unwrap().line, 3);
    assert!(definition(&json!(null)).is_none());
    assert!(definition(&json!([])).is_none());
}

#[test]
fn completions_take_their_edit_sort_and_lose_snippet_marks() {
    let lines = Lines::new("self.pri");
    let result = json!({"isIncomplete": false, "items": [
        {"label": "println!", "insertTextFormat": 2, "insertText": "println!(${1:fmt})$0",
         "sortText": "b"},
        {"label": "print", "sortText": "a", "detail": "fn print()",
         "textEdit": {"range": {"start": {"line": 0, "character": 5},
             "end": {"line": 0, "character": 8}}, "newText": "print"}},
        {"noLabel": true}
    ]});
    let found = completions(&result, &lines, Encoding::Utf16);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].label, "print", "by sort text");
    assert_eq!(found[0].range, Some(5..8));
    assert_eq!(found[0].detail.as_deref(), Some("fn print()"));
    assert_eq!(found[1].text, "println!(fmt)");
    assert_eq!(found[1].range, None);
    assert_eq!(
        completions(&json!([{"label": "a"}]), &lines, Encoding::Utf16)[0].text,
        "a"
    );
    assert!(completions(&json!(null), &lines, Encoding::Utf16).is_empty());
}

#[test]
fn snippets_keep_defaults_and_escapes() {
    assert_eq!(plain("f(${1:a}, ${2})$0"), "f(a, )");
    assert_eq!(plain("${1:outer ${2:inner}}"), "outer inner");
    assert_eq!(plain("${1:{x\\}}"), "{x}");
    assert_eq!(plain("cost: \\$5"), "cost: $5");
}

#[test]
fn edits_come_last_first() {
    let lines = Lines::new("a  b\nc");
    let result = json!([
        {"range": {"start": {"line": 0, "character": 1}, "end": {"line": 0, "character": 3}}, "newText": " "},
        {"range": {"start": {"line": 1, "character": 0}, "end": {"line": 1, "character": 0}}, "newText": "  "}
    ]);
    let found = edits(&result, &lines, Encoding::Utf16);
    assert_eq!(found, [(5..5, "  ".to_owned()), (1..3, " ".to_owned())]);
}

#[test]
fn file_paths_and_uris_round_trip() {
    let path = std::env::temp_dir().join("a b").join("đ.rs");
    let named = uri(&path).unwrap();
    assert!(named.starts_with("file://"));
    assert_eq!(path_of(&named).unwrap(), path);
    assert!(uri(Path::new("relative.rs")).is_none());
    assert!(path_of("https://example.com/x").is_none());
}
