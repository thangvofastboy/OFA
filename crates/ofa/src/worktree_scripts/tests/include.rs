#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

#[cfg(not(windows))]
#[gpui::test]
fn setup_copies_worktreeinclude_before_reading_scripts(cx: &mut gpui::TestAppContext) {
    let dir = tempfile::Builder::new()
        .prefix("setup_inc_")
        .tempdir()
        .unwrap();
    let (main, linked) = (dir.path().join("main"), dir.path().join("linked"));
    std::fs::create_dir(&main).unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(&main)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .expect("git");
        assert!(out.status.success(), "{out:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(main.join(".gitignore"), ".herdr/\n").unwrap();
    std::fs::write(main.join("README.md"), "ok\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "init"]);
    git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "linked",
        linked.to_str().unwrap(),
    ]);
    std::fs::write(main.join(".worktreeinclude"), ".herdr/worktree.toml\n").unwrap();
    std::fs::create_dir_all(main.join(".herdr")).unwrap();
    std::fs::write(main.join(config::PATH), "[scripts]\nsetup = \"echo hi\"\n").unwrap();

    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.endpoints[0].connection.target = herdr_client::ConnectTarget::Local;
            let mut l = launch(view, ScriptKind::Setup, Some(&linked));
            l.checkout = Some(Checkout {
                path: linked.to_str().unwrap().into(),
                root: Some(main.to_str().unwrap().into()),
            });
            view.start_worktree_script(l, cx).unwrap();
        })
    });
    cx.run_until_parked();
    assert!(linked.join(config::PATH).exists());
    view.read_with(cx, |view, _| {
        assert!(matches!(
            view.worktree_script.as_ref().map(|job| &job.step),
            Some(Step::Asking { .. })
        ));
    });
}
