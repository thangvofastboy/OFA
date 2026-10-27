//! Making, renaming and deleting files from the tree.
use super::*;
use crate::ide::naming::Ask;

fn ask(view: &Entity<HerdrWindow>, ask: Ask, typed: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| view.update(cx, |view, cx| view.begin_naming(ask, window, cx)));
    if !typed.is_empty() {
        cx.simulate_keystrokes(&format!(
            "{}-a",
            if cfg!(target_os = "macos") {
                "cmd"
            } else {
                "ctrl"
            }
        ));
        cx.simulate_input(typed);
    }
    draw(cx);
    assert!(cx.debug_bounds("ide-naming").is_some());
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    draw(cx);
}

#[gpui::test]
fn a_new_file_is_made_listed_and_opened(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, dir.path());
    toggle(&view, cx);
    let row = cx.debug_bounds("ide-tree-README.md").unwrap();
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Right,
        position: row.center(),
        modifiers: gpui::Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    draw(cx);
    assert!(
        cx.debug_bounds("ide-tree-menu").is_some(),
        "a right-click opens the menu"
    );
    let create = Ask::Create {
        dir: "src".into(),
        folder: false,
    };
    ask(&view, create, "view/main.rs", cx);
    assert!(dir.path().join("src/view/main.rs").is_file());
    assert!(
        listed(&view, cx).contains(&"src/view/main.rs".to_owned()),
        "revealed"
    );
    view.read_with(cx, |view, cx| {
        let opened = view
            .code_views
            .values()
            .any(|code| code.editor.read(cx).path().ends_with("src/view/main.rs"));
        assert!(opened, "it opens in a code tab");
    });
    assert!(cx.debug_bounds("ide-naming").is_none());
}

#[gpui::test]
fn rename_takes_the_typed_name_and_delete_asks_first(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, dir.path());
    toggle(&view, cx);
    ask(
        &view,
        Ask::Rename {
            path: "README.md".into(),
        },
        "NOTES.md",
        cx,
    );
    assert!(dir.path().join("NOTES.md").is_file());
    assert!(!dir.path().join("README.md").exists());
    let delete = Ask::Delete {
        path: "src".into(),
        folder: true,
    };
    cx.update(|window, cx| view.update(cx, |view, cx| view.begin_naming(delete, window, cx)));
    draw(cx);
    assert!(
        dir.path().join("src").exists(),
        "nothing goes before the answer"
    );
    let confirm = cx.debug_bounds("ide-delete-confirm").unwrap();
    cx.simulate_click(confirm.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    assert!(!dir.path().join("src").exists());
    assert_eq!(listed(&view, cx), ["NOTES.md"]);
}

#[gpui::test]
fn a_bad_name_is_refused_with_its_reason(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, dir.path());
    toggle(&view, cx);
    ask(
        &view,
        Ask::Create {
            dir: String::new(),
            folder: false,
        },
        "../out.rs",
        cx,
    );
    assert!(!dir.path().parent().unwrap().join("out.rs").exists());
    view.read_with(cx, |view, _| {
        let (flash, _) = view.flash.as_ref().unwrap();
        let reason = crate::Error::from(crate::ide::Error::InvalidName).to_string();
        assert_eq!(flash.text.as_ref(), reason);
    });
}
