use super::*;
use crate::company::PushScope;

fn settings() -> hook::Settings {
    hook::Settings {
        version: hook::Settings::VERSION,
        company: "shop".into(),
        member: Some("ada".into()),
        repo: Uuid::nil(),
        repo_path: "/src/shop".into(),
        repo_remote: None,
        run: "r1".into(),
        protected: vec!["main".into()],
        scope: "unprotected".into(),
    }
}

#[test]
fn the_hook_carries_the_marker_the_bypass_warning_and_the_executable() {
    let script = hook::script(Some(Path::new("/opt/o'fa")), Path::new("/src/.git/hooks"));
    assert!(script.starts_with("#!/bin/sh\n"));
    assert!(hook::managed(&script));
    assert!(script.contains("--no-verify"));
    assert!(script.contains(r#"ofa='/opt/o'\''fa'"#));
    assert!(script.contains("guard check-push --config"));
    assert!(!hook::managed("#!/bin/sh\necho mine\n"));
}

#[test]
fn files_forward_only_known_client_hooks_found_in_the_repository() {
    let existing = ["custom", "pre-commit", "pre-push"].map(String::from);
    let files = hook::files(&settings(), None, Path::new("/r/.git/hooks"), &existing).unwrap();
    let names: Vec<&str> = files.files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["guard.json", "pre-commit", "pre-push", "protected"]);
    let stub = &files.files[1].1;
    assert!(hook::managed(stub));
    assert!(stub.contains("hook='/r/.git/hooks/pre-commit'"));
    let json: hook::Settings = serde_json::from_str(&files.files[0].1).unwrap();
    assert_eq!(json, settings());
}

#[test]
fn an_unknown_scope_pushes_nothing() {
    let mut odd = settings();
    odd.scope = "everything".into();
    assert_eq!(odd.push_scope(), PushScope::None);
}

#[cfg(unix)]
mod running {
    use super::super::shell_patterns::refused_by_hook;
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn hook_dir(scope: PushScope, ofa: Option<&Path>, shared: &Path) -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join(hook::HOOK), hook::script(ofa, shared)).unwrap();
        fs::write(
            temp.path().join(hook::PROTECTED),
            patterns::file(scope, &["main".into()]),
        )
        .unwrap();
        temp
    }

    fn executable(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn without_ofa_the_scope_decides() {
        let none = Path::new("/nonexistent-hooks");
        let dir = hook_dir(PushScope::None, None, none);
        assert!(refused_by_hook(dir.path(), "feature"));
        let dir = hook_dir(PushScope::Unprotected, None, none);
        assert!(refused_by_hook(dir.path(), "main"));
        assert!(!refused_by_hook(dir.path(), "feature"));
        let dir = hook_dir(PushScope::Any, None, none);
        assert!(!refused_by_hook(dir.path(), "main"));
        // An `ofa` that is gone falls back too.
        let dir = hook_dir(PushScope::Unprotected, Some(Path::new("/gone/ofa")), none);
        assert!(refused_by_hook(dir.path(), "main"));
    }

    #[test]
    fn ofa_decides_when_present_and_the_repositorys_hook_runs_after() {
        let temp = tempfile::tempdir().unwrap();
        let log = temp.path().join("log");
        let ofa = temp.path().join("bin/ofa");
        executable(
            &ofa,
            &format!(
                "#!/bin/sh\nprintf '%s ' \"$@\" >> '{log}'\ncat >> '{log}'\ncase \"$(cat '{log}')\" in *refs/heads/main*) exit 1 ;; esac\nexit 0\n",
                log = log.display()
            ),
        );
        let shared = temp.path().join("shared");
        let seen = temp.path().join("seen");
        executable(
            &shared.join(hook::HOOK),
            &format!("#!/bin/sh\ncat > '{}'\n", seen.display()),
        );
        // The patterns would allow `main`: `ofa` refuses it.
        let dir = hook_dir(PushScope::Any, Some(&ofa), &shared);
        assert!(refused_by_hook(dir.path(), "main"));
        assert!(!seen.exists(), "the repository's hook ran after a refusal");
        fs::remove_file(&log).unwrap();
        assert!(!refused_by_hook(dir.path(), "feature"));
        let asked = fs::read_to_string(&log).unwrap();
        assert!(asked.contains("guard check-push --config"), "{asked}");
        assert!(asked.contains("refs/heads/feature"), "{asked}");
        let forwarded = fs::read_to_string(&seen).unwrap();
        assert!(forwarded.contains("refs/heads/feature"), "{forwarded}");
    }
}
