use super::*;

fn files(fixture: &Fixture) -> hook::Files {
    let layout = git::layout(&fixture.worktree).unwrap();
    let settings = hook::Settings {
        version: hook::Settings::VERSION,
        company: "shop".into(),
        member: None,
        repo: Uuid::nil(),
        repo_path: fixture.main.clone(),
        repo_remote: None,
        run: "r1".into(),
        protected: vec!["main".into()],
        scope: "unprotected".into(),
    };
    hook::files(&settings, None, &layout.shared_hooks(), &[]).unwrap()
}

#[test]
fn install_scopes_the_hooks_path_to_the_worktree_and_uninstall_undoes_it() {
    let fixture = fixture();
    if hooks_path_preset(&fixture) {
        return;
    }
    let layout = git::layout(&fixture.worktree).unwrap();
    assert_ne!(layout.git_dir, layout.common_dir);
    assert_eq!(git::state(&layout).unwrap(), git::State::Absent);
    assert!(git::install(&layout, &files(&fixture)).unwrap());
    assert_eq!(git::state(&layout).unwrap(), git::State::Installed);
    let managed = layout.managed();
    assert!(managed.starts_with(&layout.git_dir));
    assert!(managed.join(hook::HOOK).is_file());
    assert_eq!(
        git(
            &fixture.worktree,
            &["config", "--worktree", "--get", "core.hooksPath"]
        ),
        managed.to_string_lossy()
    );
    // The main checkout and the shared hooks are untouched.
    let main = Command::new("git")
        .args(["-C", fixture.main.to_str().unwrap()])
        .args(["config", "--get", "core.hooksPath"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(!main.status.success(), "the main checkout got a hooks path");
    assert!(!layout.shared_hooks().join(hook::HOOK).exists());
    // A second install changes nothing.
    assert!(!git::install(&layout, &files(&fixture)).unwrap());
    assert!(git::uninstall(&layout).unwrap());
    assert_eq!(git::state(&layout).unwrap(), git::State::Absent);
    assert!(!managed.exists());
    assert!(!git::uninstall(&layout).unwrap());
}

#[test]
fn a_hooks_path_the_user_set_is_refused_and_kept() {
    let fixture = fixture();
    if hooks_path_preset(&fixture) {
        return;
    }
    git(&fixture.main, &["config", "core.hooksPath", ".husky"]);
    let layout = git::layout(&fixture.worktree).unwrap();
    assert_eq!(
        git::state(&layout).unwrap(),
        git::State::Foreign(".husky".into())
    );
    let refused = git::install(&layout, &files(&fixture)).unwrap_err();
    assert!(
        matches!(&refused, Error::ForeignHooksPath { path, .. } if path == ".husky"),
        "{refused:?}"
    );
    assert!(!layout.managed().exists());
    assert!(!git::uninstall(&layout).unwrap());
    assert_eq!(
        git(&fixture.main, &["config", "--get", "core.hooksPath"]),
        ".husky"
    );
}

#[test]
fn the_main_worktree_and_a_directory_ofa_did_not_make_are_refused() {
    let fixture = fixture();
    if hooks_path_preset(&fixture) {
        return;
    }
    let main = git::layout(&fixture.main).unwrap();
    assert_eq!(git::state(&main).unwrap(), git::State::NotLinked);
    assert!(matches!(
        git::install(&main, &files(&fixture)),
        Err(Error::NotLinked { .. })
    ));
    let layout = git::layout(&fixture.worktree).unwrap();
    fs::create_dir_all(layout.managed()).unwrap();
    fs::write(layout.managed().join(hook::HOOK), "#!/bin/sh\nexit 0\n").unwrap();
    assert!(matches!(
        git::install(&layout, &files(&fixture)),
        Err(Error::ForeignDirectory { .. })
    ));
    assert!(!git::uninstall(&layout).unwrap());
    assert!(layout.managed().join(hook::HOOK).exists());
}

#[test]
fn removing_the_worktree_removes_the_hook_with_it() {
    let fixture = fixture();
    if hooks_path_preset(&fixture) {
        return;
    }
    let layout = git::layout(&fixture.worktree).unwrap();
    git::install(&layout, &files(&fixture)).unwrap();
    git(
        &fixture.main,
        &[
            "worktree",
            "remove",
            "--force",
            fixture.worktree.to_str().unwrap(),
        ],
    );
    assert!(!layout.managed().exists());
    assert!(!layout.git_dir.exists());
}

#[cfg(unix)]
#[test]
fn installed_hooks_refuse_a_real_push_to_a_protected_branch() {
    let fixture = fixture();
    if hooks_path_preset(&fixture) {
        return;
    }
    let remote = fixture.temp.path().join("remote.git");
    git(
        fixture.temp.path(),
        &["init", "-q", "--bare", remote.to_str().unwrap()],
    );
    git(
        &fixture.main,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    let layout = git::layout(&fixture.worktree).unwrap();
    git::install(&layout, &files(&fixture)).unwrap();
    let push = |refspec: &str| {
        Command::new("git")
            .args([
                "-C",
                fixture.worktree.to_str().unwrap(),
                "push",
                "-q",
                "origin",
            ])
            .arg(refspec)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap()
    };
    let refused = push("agent/work:main");
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("protected branch"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(push("agent/work:agent/work").status.success());
}

#[cfg(unix)]
#[test]
fn a_changed_hook_is_replaced_whole_with_its_mode_set() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let fixture = fixture();
    if hooks_path_preset(&fixture) {
        return;
    }
    let layout = git::layout(&fixture.worktree).unwrap();
    let files = files(&fixture);
    assert!(git::install(&layout, &files).unwrap());
    let hook = layout.managed().join(hook::HOOK);
    let before = fs::metadata(&hook).unwrap().ino();
    let mut stale = fs::read_to_string(&hook).unwrap();
    stale.push_str("\n# stale\n");
    fs::write(&hook, stale).unwrap();
    assert!(git::install(&layout, &files).unwrap());
    // A rename, never an in-place rewrite git could run half-written.
    assert_ne!(fs::metadata(&hook).unwrap().ino(), before);
    for (name, text) in &files.files {
        let mode = fs::metadata(layout.managed().join(name))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        let wanted = if text.starts_with("#!") { 0o755 } else { 0o644 };
        assert_eq!(mode, wanted, "{name}");
    }
}
