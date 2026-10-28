#![allow(clippy::unwrap_used)]
// Not a glob: the parent's `gpui::*` would shadow the `#[test]` that
// `gpui::test` expands to.
use super::{CodeFile, edit::State, outline};
use crate::{
    HerdrWindow,
    browser::{Location, Store, scope},
    code_index::Kind,
    editor::EditorTarget,
};
use gpui::{Entity, TestAppContext, VisualTestContext};
use std::sync::Arc;

#[test]
fn saved_code_tabs_are_checked_when_read() {
    let absolute = std::env::temp_dir().join("main.rs");
    let saved = |path: &str| {
        serde_json::json!({"kind": "code", "file": {"path": path, "line": 4}}).to_string()
    };
    let location: Location = serde_json::from_str(&saved(absolute.to_str().unwrap())).unwrap();
    assert!(!location.is_page());
    assert_eq!(location.default_title(), "main.rs");
    let Location::Code { file } = location else {
        panic!("not a code tab");
    };
    assert_eq!(file.line, Some(4));
    for bad in ["", "relative/main.rs", "/a\nb.rs"] {
        assert!(
            serde_json::from_str::<Location>(&saved(bad)).is_err(),
            "{bad:?}"
        );
    }
}

#[test]
fn the_outline_lists_a_files_definitions() {
    let text = "pub struct Pane;\n\nimpl Pane {\n    fn a_much_longer_line(&self) {}\n}";
    let entries: Vec<_> = outline(std::path::Path::new("/src/lib.rs"), text)
        .into_iter()
        .map(|entry| (entry.name, entry.kind, entry.line))
        .collect();
    assert_eq!(
        entries,
        [
            ("Pane".to_owned(), Kind::Type, 1),
            ("impl Pane".to_owned(), Kind::Implementation, 3),
            ("a_much_longer_line".to_owned(), Kind::Method, 4),
        ]
    );
    assert!(outline(std::path::Path::new("/notes.txt"), text).is_empty());
}

fn window(cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    cx.add_window_view(|window, cx| {
        let mut view = crate::sidebar::layout_tests::fixture_window(window, cx);
        let mut shown = serde_json::to_value(crate::sidebar::layout_tests::snapshot(1)).unwrap();
        shown["focused_workspace_id"] = "w0".into();
        view.live.snapshot = Some(Arc::new(serde_json::from_value(shown).unwrap()));
        view
    })
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
}

#[gpui::test]
fn a_code_tab_shows_its_file_at_a_line_and_keeps_one_tab_per_file(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    let source: String = (1..=80).map(|i| format!("fn f{i}() {{}}\n")).collect();
    std::fs::write(&path, source).unwrap();
    let (view, cx) = window(cx);
    let open = |line: u32, view: &Entity<HerdrWindow>, cx: &mut VisualTestContext| {
        let target = EditorTarget {
            path: path.clone(),
            line: Some(line),
        };
        cx.update(|window, cx| {
            view.update(cx, |view, cx| view.open_code_view(&target, window, cx))
        });
        cx.run_until_parked();
    };
    open(40, &view, cx);
    draw(cx);
    view.read_with(cx, |view, cx| {
        let code = view.code_views.values().next().unwrap();
        assert_eq!(code.shown(cx), (40, Some(80)));
        assert_eq!(code.entries.len(), 80, "outlined as Rust");
    });
    assert!(cx.debug_bounds("code-view").is_some());
    assert!(cx.debug_bounds("code-editor").is_some());

    // The same file again reuses its tab and moves to the new line.
    open(2, &view, cx);
    view.read_with(cx, |view, cx| {
        assert_eq!(view.code_views.len(), 1);
        let tabs = cx.global::<Store>();
        let (scope, workspace) = view.browser_key().unwrap();
        assert_eq!(tabs.in_workspace(&scope, &workspace).count(), 1);
        assert_eq!(view.code_views.values().next().unwrap().shown(cx).0, 2);
    });

    // Open in Editor starts the terminal editor at the caret's line, which
    // this fixture's missing connection refuses.
    let id = view.read_with(cx, |view, _| *view.code_views.keys().next().unwrap());
    cx.update(|_, cx| view.update(cx, |view, cx| view.open_code_view_in_editor(id, cx)));
    let refusal = if crate::editor::SUPPORTED {
        crate::Error::NotConnected
    } else {
        crate::Error::Editor(crate::editor::Error::Unsupported)
    };
    view.read_with(cx, |view, _| {
        let (flash, _) = view.flash.as_ref().unwrap();
        assert_eq!(flash.text.as_ref(), refusal.to_string());
    });
}

#[gpui::test]
fn a_restored_code_tab_reads_its_file_once_shown_and_a_closed_one_is_forgotten(
    cx: &mut TestAppContext,
) {
    let (view, cx) = window(cx);
    let id = cx.update(|_, cx| {
        let tab_scope = scope(&view.read(cx).endpoints[0]);
        let file = CodeFile {
            path: std::env::temp_dir()
                .join("ofa-missing-code-tab.rs")
                .to_str()
                .unwrap()
                .into(),
            line: None,
        };
        Store::update(cx, |store| {
            store.open(tab_scope, "w0", Some(Location::Code { file }), None)
        })
        .unwrap()
    });
    // A tab no group shows is not read until it is brought up.
    cx.update(|_, cx| view.update(cx, |view, cx| view.poll_code_views(cx)));
    view.read_with(cx, |view, _| assert!(view.code_views.is_empty()));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.show_browser_tab(id, window, cx);
            view.poll_code_views(cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |view, cx| {
        let editor = view.code_views[&id].editor.read(cx);
        assert!(matches!(editor.state, State::Failed(_)));
    });
    cx.update(|_, cx| {
        Store::update(cx, |store| store.close(id));
        view.update(cx, |view, cx| {
            view.poll_code_views(cx);
            assert!(view.code_views.is_empty());
        })
    });
}

#[gpui::test]
fn reopening_a_code_tab_reads_its_file_again(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    std::fs::write(&path, "fn old() {}\n").unwrap();
    let (view, cx) = window(cx);
    let open = |line: u32, view: &Entity<HerdrWindow>, cx: &mut VisualTestContext| {
        let target = EditorTarget {
            path: path.clone(),
            line: Some(line),
        };
        cx.update(|window, cx| {
            view.update(cx, |view, cx| view.open_code_view(&target, window, cx))
        });
        cx.run_until_parked();
    };
    open(1, &view, cx);
    // An agent edits the file, and a newer index points into the new text.
    std::fs::write(&path, "fn old() {}\nfn new() {}\nfn newer() {}\n").unwrap();
    open(3, &view, cx);
    view.read_with(cx, |view, cx| {
        assert_eq!(view.code_views.len(), 1);
        let code = view.code_views.values().next().unwrap();
        assert_eq!(code.shown(cx), (3, Some(3)));
        assert!(code.editor.read(cx).text().ends_with("fn newer() {}\n"));
    });
}

mod editing;

mod find;
mod lines;

mod lsp;
mod saving;

mod blame;
mod changes;
mod ide_features;
mod lsp_more;
mod status_bar;
