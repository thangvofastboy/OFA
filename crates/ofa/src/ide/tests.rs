#![allow(clippy::unwrap_used)]
// Not a glob: the parent's `gpui::*` would shadow the `#[test]` that
// `gpui::test` expands to.
use super::{Listing, explorer::RowKind};
use crate::{HerdrWindow, browser::Pick, controls::Command};
use gpui::{Entity, TestAppContext, VisualTestContext};
use std::{path::Path, sync::Arc, time::Duration};

fn checkout() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let status = std::process::Command::new("git")
        .args(["init", "-q"])
        .arg(root)
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/lib.rs"), "pub fn alpha() {}\n").unwrap();
    std::fs::write(root.join("README.md"), "# hi\n").unwrap();
    dir
}

fn window<'a>(
    cx: &'a mut TestAppContext,
    cwd: &Path,
) -> (Entity<HerdrWindow>, &'a mut VisualTestContext) {
    let cwd = cwd.to_str().unwrap().to_owned();
    cx.add_window_view(move |window, cx| {
        let mut view = crate::sidebar::layout_tests::fixture_window(window, cx);
        let mut shown = serde_json::to_value(crate::sidebar::layout_tests::snapshot(1)).unwrap();
        shown["focused_workspace_id"] = "w0".into();
        shown["focused_pane_id"] = "w0:p1".into();
        shown["focused_tab_id"] = "t0".into();
        shown["panes"] = serde_json::json!([{
            "pane_id": "w0:p1", "workspace_id": "w0", "tab_id": "t0", "label": null,
            "cwd": cwd, "foreground_cwd": null, "focused": true,
            "right_click_passthrough": false
        }]);
        view.live.snapshot = Some(Arc::new(serde_json::from_value(shown).unwrap()));
        view
    })
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
}

fn toggle(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.command(Command::ToggleIdeMode, window, cx)
        })
    });
    cx.run_until_parked();
    draw(cx);
}

/// The paths the tree shows, folders and files alike.
fn listed(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| match &view.ide.listing {
        Listing::Ready(tree) => tree.rows().iter().map(|row| row.path.clone()).collect(),
        _ => Vec::new(),
    })
}

#[gpui::test]
fn ide_mode_stacks_the_groups_and_lists_the_checkout(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, &dir.path().join("src"));
    draw(cx);
    assert!(cx.debug_bounds("ide-tree").is_none());
    toggle(&view, cx);
    view.read_with(cx, |view, _| {
        assert!(view.ide_on());
        assert!(view.is_split(), "code tabs above, the terminal below");
        let slots = view.group_slots();
        let bottom = slots.last().unwrap().id;
        assert!(matches!(view.group_pick(bottom), Some(Pick::Herdr(_))));
        assert_eq!(view.ide_editor_group(), Some(slots[0].id));
    });
    assert!(cx.debug_bounds("ide-tree").is_some());
    let top = cx.debug_bounds("group-divider-0").unwrap();
    assert!(top.size.width > top.size.height, "the divider lies across");
    assert_eq!(listed(&view, cx), ["src", "README.md"]);

    // A folder opens, and a file opens as a code tab in the editor group.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.toggle_tree_folder("src", cx);
            view.open_from_tree("src/lib.rs", window, cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(listed(&view, cx), ["src", "src/lib.rs", "README.md"]);
    view.read_with(cx, |view, cx| {
        let (&id, code) = view.code_views.iter().next().unwrap();
        assert!(code.editor.read(cx).text().contains("alpha"));
        let editor = view.ide_editor_group().unwrap();
        assert_eq!(view.group_pick(editor), Some(Pick::Page(id)));
        assert_eq!(view.ide.selected.as_deref(), Some("src/lib.rs"));
    });

    toggle(&view, cx);
    view.read_with(cx, |view, _| {
        assert!(!view.ide_on());
        assert!(view.ide_editor_group().is_none());
    });
    assert!(cx.debug_bounds("ide-tree").is_none());
}

#[gpui::test]
fn the_tree_follows_files_an_agent_adds(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, dir.path());
    toggle(&view, cx);
    cx.update(|_, cx| view.update(cx, |view, cx| view.toggle_tree_folder("src", cx)));
    std::fs::write(dir.path().join("src/new.rs"), "fn new() {}\n").unwrap();
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    assert!(listed(&view, cx).contains(&"src/new.rs".to_owned()));
    let marked = view.read_with(cx, |view, _| match &view.ide.listing {
        Listing::Ready(tree) => tree
            .rows()
            .iter()
            .find(|row| row.path == "src/new.rs")
            .map(|row| row.kind),
        _ => None,
    });
    assert_eq!(
        marked,
        Some(RowKind::File(Some(crate::project_files::Change::Untracked)))
    );
}

#[gpui::test]
fn without_a_local_checkout_the_tree_says_why(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (view, cx) = window(cx, dir.path());
    toggle(&view, cx);
    view.read_with(cx, |view, _| {
        assert!(matches!(view.ide.listing, Listing::Failed(_)));
    });
    assert!(cx.debug_bounds("ide-tree-error").is_some());
}

mod blame;
mod explorer_mode;
mod files;
mod icons;
mod projects;
mod terminal_side;
mod titlebar_ends;
