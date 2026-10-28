//! Blame from the tree: a row's tooltip names its last commit, and a file's
//! menu opens it with every line's blame.
use super::*;
use crate::ide::last_commit::{self, Last};

/// `checkout()` with its files committed by Ann, then `README.md` edited.
fn committed() -> tempfile::TempDir {
    let dir = checkout();
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(["-c", "user.name=Ann", "-c", "user.email=a@example.invalid"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
    };
    git(&["add", "-A"]);
    git(&["commit", "-qm", "add the library"]);
    dir
}

#[test]
fn the_last_commit_is_read_and_described() {
    let dir = committed();
    let Last::Commit {
        author, subject, ..
    } = last_commit::read(dir.path(), "src/lib.rs")
    else {
        panic!("no commit");
    };
    assert_eq!(
        (author.as_str(), subject.as_str()),
        ("Ann", "add the library")
    );
    // A folder's last commit is its newest file's.
    assert!(matches!(
        last_commit::read(dir.path(), "src"),
        Last::Commit { .. }
    ));
    std::fs::write(dir.path().join("new.rs"), "x").unwrap();
    assert_eq!(last_commit::read(dir.path(), "new.rs"), Last::None);

    let parsed = last_commit::parse("abc1234\u{1f}Bob\u{1f}0\u{1f}fix \u{202e}it\n");
    assert_eq!(
        parsed,
        Last::Commit {
            short: "abc1234".into(),
            author: "Bob".into(),
            time: 0,
            subject: "fix it".into(),
        }
    );
    assert!(last_commit::describe(&parsed, 0).starts_with("abc1234 \u{b7} Bob, "));
    assert_eq!(last_commit::parse(""), Last::None);
}

#[gpui::test]
fn a_files_menu_blames_it_and_a_hover_reads_its_commit(cx: &mut TestAppContext) {
    let dir = committed();
    let (view, cx) = window(cx, dir.path());
    toggle(&view, cx);
    cx.update(|_, cx| view.update(cx, |view, cx| view.want_last_commit("README.md", cx)));
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        let hint = view.ide.last_commits.clone();
        assert!(matches!(hint.peek("README.md"), Some(Last::Commit { .. })));
    });

    let row = cx.debug_bounds("ide-tree-README.md").unwrap();
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Right,
        position: row.center(),
        modifiers: gpui::Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    draw(cx);
    let blame = cx.debug_bounds("ide-menu-blame").unwrap();
    cx.simulate_click(blame.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    draw(cx);
    view.read_with(cx, |view, cx| {
        let code = view.code_views.values().next().unwrap();
        assert!(code.editor.read(cx).blame_on());
    });
}
