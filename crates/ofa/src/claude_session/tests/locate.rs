//! Finding a transcript: the checks moved here from the phone's last-reply
//! reader, the config folder a match names, and the bounded reads.
use super::*;
use crate::claude_session::locate::{self, ConfigDir, find, newest_for_cwd};

#[test]
fn a_session_id_finds_its_transcript_in_any_project() {
    let home = Home::new();
    let path = home.transcript(&lines(&[prompt("go")]));
    let found = find(&home.roots(), &session()).unwrap();
    assert_eq!(found.transcript, path.canonicalize().unwrap());
    assert!(!found.ambiguous);
}

#[test]
fn a_session_id_is_checked_before_it_joins_a_path() {
    let home = Home::new();
    fs::write(home.path().join("secret.jsonl"), b"{}").unwrap();
    for id in [
        "../secret",
        "a/b",
        "",
        "id with space",
        "é",
        &"a".repeat(65),
    ] {
        let found = find(&home.roots(), &Session::Id(id.to_owned()));
        assert!(matches!(found, Err(Error::BadId)), "{id:?}");
    }
    assert!(matches!(
        find(&home.roots(), &Session::Id("0000-none".to_owned())),
        Err(Error::NoTranscript)
    ));
}

#[cfg(unix)]
#[test]
fn a_symlink_out_of_the_projects_folder_is_refused() {
    let home = Home::new();
    let outside = home.path().join("secret.jsonl");
    fs::write(&outside, b"{}").unwrap();
    std::os::unix::fs::symlink(
        &outside,
        home.projects().join(format!("-work-app/{SESSION}.jsonl")),
    )
    .unwrap();
    assert!(matches!(
        find(&home.roots(), &session()),
        Err(Error::Outside)
    ));
    assert!(matches!(
        find(&home.roots(), &Session::Path(outside)),
        Err(Error::Outside)
    ));
}

#[cfg(unix)]
#[test]
fn a_file_swapped_for_a_symlink_after_resolving_is_not_read() {
    let home = Home::new();
    let real = home.transcript(b"{}\n");
    assert!(locate::tail(&real, 1024).is_ok());
    assert!(locate::head(&real, 1024).is_ok());
    let link = home.projects().join("-work-app/swapped.jsonl");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(matches!(locate::tail(&link, 1024), Err(Error::Outside)));
    assert!(matches!(locate::head(&link, 1024), Err(Error::Outside)));
}

#[cfg(unix)]
#[test]
fn a_symlinked_file_that_stays_inside_is_fine() {
    let home = Home::new();
    let real = home.transcript(b"{}\n");
    let link = home.projects().join("link.jsonl");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let found = find(&home.roots(), &Session::Path(link)).unwrap();
    assert_eq!(found.transcript, real.canonicalize().unwrap());
}

#[test]
fn a_path_session_must_be_a_transcript_inside_the_folder() {
    let home = Home::new();
    let inside = home.transcript(b"{}\n");
    assert!(find(&home.roots(), &Session::Path(inside)).is_ok());
    let dotted = home.projects().join("-work-app/../../secret.jsonl");
    fs::write(home.path().join("secret.jsonl"), b"{}").unwrap();
    for path in [
        dotted,
        "/etc/passwd".into(),
        Path::new("relative.jsonl").to_owned(),
    ] {
        let found = find(&home.roots(), &Session::Path(path));
        assert!(matches!(found, Err(Error::Outside | Error::NoTranscript)));
    }
    // A folder with a transcript's name is not one.
    let folder = home.projects().join("-work-app/dir.jsonl");
    fs::create_dir(&folder).unwrap();
    assert!(matches!(
        find(&home.roots(), &Session::Path(folder)),
        Err(Error::NoTranscript)
    ));
    let wrong = home.projects().join("-work-app/notes.txt");
    fs::write(&wrong, b"hi").unwrap();
    assert!(matches!(
        find(&home.roots(), &Session::Path(wrong)),
        Err(Error::NoTranscript)
    ));
}

#[test]
fn a_missing_projects_folder_is_no_transcript() {
    let dir = tempfile::tempdir().unwrap();
    let roots = [Root {
        origin: ConfigOrigin::Default,
        path: dir.path().join("none"),
    }];
    assert!(matches!(find(&roots, &session()), Err(Error::NoTranscript)));
}

fn profile_home() -> (Home, PathBuf) {
    let home = Home::new();
    let profile = home
        .path()
        .join("home/.config/claude-cli-profiles/.sessions/work");
    fs::create_dir_all(profile.join("projects/-w")).unwrap();
    fs::write(
        profile.join(format!("projects/-w/{SESSION}.jsonl")),
        b"{}\n",
    )
    .unwrap();
    (home, profile)
}

#[test]
fn a_profiles_session_folder_is_a_root_and_names_its_config() {
    let (home, profile) = profile_home();
    let user_home = home.path().join("home");
    let roots = allowed_roots(vec![home.projects()], &user_home);
    assert!(
        roots
            .iter()
            .any(|root| root.origin == ConfigOrigin::Profile("work".into()))
    );
    let found = find(&roots, &session()).unwrap();
    assert_eq!(
        found.config,
        ConfigDir {
            dir: profile.clone(),
            origin: ConfigOrigin::Profile("work".into()),
        }
    );
    assert_eq!(found.config.profile(), Some("work"));
    assert_eq!(
        found.config.state_file(&user_home),
        profile.join(".claude.json")
    );
    assert_eq!(
        found.config.env(),
        crate::extensions::ConfigEnv::Dir(&profile)
    );
    // Not a root of its own: the first alone does not find it.
    assert!(matches!(
        find(&home.roots(), &session()),
        Err(Error::NoTranscript)
    ));
    let outside = home.path().join("x.jsonl");
    fs::write(&outside, b"{}").unwrap();
    assert!(matches!(
        find(&roots, &Session::Path(outside)),
        Err(Error::Outside)
    ));
}

#[test]
fn a_profile_folder_with_an_odd_name_is_not_a_root() {
    let (home, _) = profile_home();
    let sessions = home
        .path()
        .join("home/.config/claude-cli-profiles/.sessions");
    fs::create_dir_all(sessions.join(".hidden/projects")).unwrap();
    let roots = allowed_roots(Vec::new(), &home.path().join("home"));
    let names: Vec<_> = roots.iter().map(|root| root.origin.clone()).collect();
    assert_eq!(names, [ConfigOrigin::Profile("work".into())]);
}

#[test]
fn the_default_folder_has_no_config_dir_variable_and_its_state_in_home() {
    let home = Home::new();
    let user_home = home.path().join("u");
    let projects = user_home.join(".claude/projects");
    fs::create_dir_all(projects.join("-w")).unwrap();
    fs::write(projects.join(format!("-w/{SESSION}.jsonl")), b"{}\n").unwrap();
    let elsewhere = home.path().join("custom/projects");
    let roots = allowed_roots(vec![projects, elsewhere.clone()], &user_home);
    assert_eq!(roots[0].origin, ConfigOrigin::Default);
    assert_eq!(roots[1].origin, ConfigOrigin::Dir);
    let found = find(&roots, &session()).unwrap();
    assert_eq!(found.config.origin, ConfigOrigin::Default);
    assert_eq!(found.config.dir, user_home.join(".claude"));
    assert_eq!(
        found.config.state_file(&user_home),
        user_home.join(".claude.json")
    );
    assert_eq!(found.config.env(), crate::extensions::ConfigEnv::Default);
    assert_eq!(found.config.profile(), None);
}

/// A home laid out as claude-swap leaves it on this machine: the profile's
/// `projects` is a link to `~/.claude/projects`.
#[cfg(unix)]
fn shared_profile_home() -> (Home, PathBuf, PathBuf, Vec<Root>) {
    let home = Home::new();
    let user_home = home.path().join("u");
    let projects = user_home.join(".claude/projects");
    fs::create_dir_all(projects.join("-w")).unwrap();
    fs::write(projects.join(format!("-w/{SESSION}.jsonl")), b"{}\n").unwrap();
    let profile = user_home.join(".config/claude-cli-profiles/.sessions/work");
    fs::create_dir_all(&profile).unwrap();
    std::os::unix::fs::symlink(&projects, profile.join("projects")).unwrap();
    let roots = allowed_roots(vec![projects.clone()], &user_home);
    (home, projects, profile, roots)
}

/// By id, a transcript in the shared folder cannot say which wrote it.
#[cfg(unix)]
#[test]
fn a_profile_sharing_the_default_projects_folder_is_ambiguous_by_id() {
    let (_home, _, _, roots) = shared_profile_home();
    let found = find(&roots, &session()).unwrap();
    assert!(found.ambiguous);
    assert_eq!(found.config.origin, ConfigOrigin::Default);
}

/// By path, the folder Herdr names it through says which profile wrote it.
#[cfg(unix)]
#[test]
fn a_path_through_a_profiles_linked_folder_names_that_profile() {
    let (_home, projects, profile, roots) = shared_profile_home();
    let through_profile = profile.join(format!("projects/-w/{SESSION}.jsonl"));
    let found = find(&roots, &Session::Path(through_profile)).unwrap();
    assert!(!found.ambiguous);
    assert_eq!(found.config.origin, ConfigOrigin::Profile("work".into()));
    assert_eq!(found.config.dir, profile);
    let canonical = projects.canonicalize().unwrap();
    assert_eq!(
        found.transcript,
        canonical.join(format!("-w/{SESSION}.jsonl"))
    );
    // Through the default folder it is the default's.
    let direct = projects.join(format!("-w/{SESSION}.jsonl"));
    let found = find(&roots, &Session::Path(direct)).unwrap();
    assert!(!found.ambiguous);
    assert_eq!(found.config.origin, ConfigOrigin::Default);
}

/// A path that starts under a profile's folder but leaves it is judged by
/// where it resolves, so the claim cannot widen what may be read.
#[cfg(unix)]
#[test]
fn a_dotted_path_under_a_profile_is_judged_where_it_lands() {
    let (home, _, profile, roots) = shared_profile_home();
    fs::write(home.path().join("secret.jsonl"), b"{}").unwrap();
    let escape = profile.join("projects/../../../../../../secret.jsonl");
    assert!(matches!(
        find(&roots, &Session::Path(escape)),
        Err(Error::Outside | Error::NoTranscript)
    ));
    let relative = Path::new("projects/-w").join(format!("{SESSION}.jsonl"));
    assert!(find(&roots, &Session::Path(relative)).is_err());
}

/// A `..` can cross from one profile's folder into another's, so a path
/// with one names no profile and is judged where it lands. Here `hoai`'s
/// `projects` links to `cfi`'s, so the path below lands in a folder both
/// share, though it starts in `cfi`'s and is written through `hoai`'s.
#[cfg(unix)]
#[test]
fn a_path_with_a_parent_step_names_no_profile() {
    let home = Home::new();
    let user_home = home.path().join("u");
    let sessions = user_home.join(".config/claude-cli-profiles/.sessions");
    let cfi = sessions.join("cfi/projects");
    fs::create_dir_all(cfi.join("-w")).unwrap();
    fs::write(cfi.join(format!("-w/{SESSION}.jsonl")), b"{}\n").unwrap();
    fs::create_dir_all(sessions.join("hoai")).unwrap();
    std::os::unix::fs::symlink(&cfi, sessions.join("hoai/projects")).unwrap();
    let roots = allowed_roots(Vec::new(), &user_home);
    let crossing = cfi.join(format!("../../hoai/projects/-w/{SESSION}.jsonl"));
    let found = find(&roots, &Session::Path(crossing)).unwrap();
    assert!(found.ambiguous, "{found:?}");
    // Without the `..`, the path names its profile.
    let direct = sessions.join(format!("hoai/projects/-w/{SESSION}.jsonl"));
    let found = find(&roots, &Session::Path(direct)).unwrap();
    assert!(!found.ambiguous);
    assert_eq!(found.config.origin, ConfigOrigin::Profile("hoai".into()));
}

/// The cwd fallback picks a file out of the shared folder itself, so it
/// names no profile.
#[cfg(unix)]
#[test]
fn the_cwd_fallback_in_a_shared_folder_is_ambiguous() {
    let home = Home::new();
    let user_home = home.path().join("u");
    let projects = user_home.join(".claude/projects");
    let cwd = "/work/app";
    let folder = projects.join(crate::teleport::claude_project_dir(cwd));
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("s.jsonl"), b"{}\n").unwrap();
    let profile = user_home.join(".config/claude-cli-profiles/.sessions/work");
    fs::create_dir_all(&profile).unwrap();
    std::os::unix::fs::symlink(&projects, profile.join("projects")).unwrap();
    let roots = allowed_roots(vec![projects], &user_home);
    let found = newest_for_cwd(&roots, cwd).unwrap();
    assert!(found.ambiguous);
}

#[test]
fn without_a_session_the_newest_transcript_of_the_cwd_is_taken() {
    let home = Home::new();
    let cwd = "/work/app";
    let folder = home
        .projects()
        .join(crate::teleport::claude_project_dir(cwd));
    let old = folder.join("old.jsonl");
    let new = folder.join("new.jsonl");
    fs::write(&old, b"{}\n").unwrap();
    fs::write(folder.join("notes.txt"), b"x").unwrap();
    fs::write(&new, b"{}\n").unwrap();
    let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(earlier)
        .unwrap();
    let found = newest_for_cwd(&home.roots(), cwd).unwrap();
    assert_eq!(found.transcript, new.canonicalize().unwrap());
    assert!(matches!(
        newest_for_cwd(&home.roots(), "/elsewhere"),
        Err(Error::NoTranscript)
    ));
}

#[test]
fn only_a_claude_session_names_a_transcript() {
    let pane = |session: Value| json!({ "agent": "claude", "agent_session": session });
    assert_eq!(
        session_of(&pane(
            json!({ "agent": "claude", "kind": "id", "value": "abc" })
        ))
        .unwrap(),
        Session::Id("abc".into())
    );
    assert_eq!(
        session_of(&pane(
            json!({ "agent": "claude", "kind": "path", "value": "/x/y.jsonl" })
        ))
        .unwrap(),
        Session::Path("/x/y.jsonl".into())
    );
    for other in [
        pane(json!({ "agent": "codex", "kind": "id", "value": "abc" })),
        pane(Value::Null),
        json!({ "agent": "claude" }),
    ] {
        assert!(matches!(session_of(&other), Err(Error::NotClaude)));
    }
    for odd in [
        json!({ "agent": "claude", "kind": "url", "value": "abc" }),
        json!({ "agent": "claude", "kind": "id" }),
    ] {
        assert!(matches!(session_of(&pane(odd)), Err(Error::NoTranscript)));
    }
}

#[test]
fn the_tail_starts_at_a_whole_line_and_the_head_ends_at_one() {
    let home = Home::new();
    let path = home.transcript(b"first line\nsecond\nthird line\n");
    assert_eq!(locate::tail(&path, 12).unwrap(), b"third line\n");
    assert_eq!(
        locate::tail(&path, 1024).unwrap(),
        b"first line\nsecond\nthird line\n"
    );
    assert_eq!(locate::head(&path, 14).unwrap(), b"first line\n");
    assert_eq!(locate::head(&path, 5).unwrap(), b"");
    assert_eq!(locate::head(&path, 1024).unwrap().len(), 29);
}

#[test]
fn an_unreadable_transcript_keeps_its_cause() {
    let error = locate::tail(Path::new("/nonexistent/x.jsonl"), 10).unwrap_err();
    assert!(matches!(error, Error::Read { .. }));
    assert!(std::error::Error::source(&error).is_some());
}
