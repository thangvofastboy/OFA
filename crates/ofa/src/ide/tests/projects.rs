//! Choosing the project the IDE shows, and the tree following the focus.
use super::*;

#[gpui::test]
fn the_header_lists_the_workspaces_to_switch_to(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, dir.path());
    toggle(&view, cx);
    assert!(cx.debug_bounds("ide-projects").is_none());
    cx.update(|_, cx| view.update(cx, |view, cx| view.toggle_project_picker(cx)));
    draw(cx);
    assert!(cx.debug_bounds("ide-projects").is_some());
    assert!(cx.debug_bounds("ide-project-w0").is_some());
    cx.update(|_, cx| view.update(cx, |view, cx| view.pick_project("w0", cx)));
    draw(cx);
    assert!(
        cx.debug_bounds("ide-projects").is_none(),
        "picking closes it"
    );
}

#[gpui::test]
fn the_tree_follows_the_focused_pane_to_another_checkout(cx: &mut TestAppContext) {
    let first = checkout();
    let second = checkout();
    std::fs::write(second.path().join("other.txt"), "x").unwrap();
    let (view, cx) = window(cx, first.path());
    toggle(&view, cx);
    assert_eq!(listed(&view, cx), ["src", "README.md"]);
    let moved = second.path().to_str().unwrap().to_owned();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
            snapshot.panes[0].cwd = Some(moved);
            view.live.snapshot = Some(Arc::new(snapshot));
            view.poll_ide(cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(listed(&view, cx), ["src", "README.md", "other.txt"]);
}
