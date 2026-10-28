//! The file tree's icon colours: folders and each kind of file stand apart.
use super::*;
use crate::ide::explorer::Row;

fn row(name: &str, kind: RowKind) -> Row {
    Row {
        path: name.into(),
        name: name.into(),
        depth: 0,
        kind,
    }
}

#[gpui::test]
fn folders_and_kinds_of_file_take_their_own_colours(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(crate::sidebar::layout_tests::fixture_window);
    let colours = |view: &HerdrWindow| {
        [
            row(
                "src",
                RowKind::Folder {
                    open: false,
                    changed: false,
                },
            ),
            row("main.rs", RowKind::File(None)),
            row("app.ts", RowKind::File(None)),
            row("Cargo.lock", RowKind::File(None)),
        ]
        .map(|row| view.tree_icon_colour(&row))
    };
    view.update(cx, |view, _| {
        let theme = view.theme.clone();
        let [folder, rust, typescript, lock] = colours(view);
        assert_eq!(folder, theme.ink(theme.palette[4]));
        assert_eq!(rust, theme.ink(theme.palette[1]));
        assert_ne!(rust, typescript);
        assert_eq!(lock, theme.muted, "an unknown kind stays quiet");
        view.config.colorful_icons = false;
        assert_eq!(colours(view), [theme.muted; 4]);
    });
}

#[gpui::test]
fn a_changed_file_offers_its_diff(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, &dir.path().join("src"));
    toggle(&view, cx);
    // Nothing is committed, so every file is new to Git.
    assert!(cx.debug_bounds("ide-tree-diff-README.md").is_some());
    assert!(
        cx.debug_bounds("ide-tree-diff-src").is_none(),
        "a folder has none"
    );
}
