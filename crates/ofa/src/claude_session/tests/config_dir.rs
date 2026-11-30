//! The config folder order: launch record, the transcript's own path, the
//! process environment, else ambiguous.
use super::*;
use crate::claude_session::{
    config_dir::settle,
    connectors::local_keys,
    environ::{ProcessConfig, config_in},
    launches,
    locate::{Located, find},
};

/// A default folder and one claude-swap profile whose `projects` links to
/// it, as claude-swap sets them up: one transcript, two possible writers.
#[cfg(unix)]
struct Shared {
    home: tempfile::TempDir,
}

#[cfg(unix)]
impl Shared {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let default = home.path().join(".claude/projects/-work-app");
        fs::create_dir_all(&default).unwrap();
        fs::write(default.join(format!("{SESSION}.jsonl")), b"{}\n").unwrap();
        let profile = home.path().join("profiles/work");
        fs::create_dir_all(&profile).unwrap();
        std::os::unix::fs::symlink(
            home.path().join(".claude/projects"),
            profile.join("projects"),
        )
        .unwrap();
        Self { home }
    }
    fn profile(&self) -> PathBuf {
        self.home.path().join("profiles/work")
    }
    fn roots(&self) -> Vec<Root> {
        vec![
            Root {
                origin: ConfigOrigin::Default,
                path: self.home.path().join(".claude/projects"),
            },
            Root {
                origin: ConfigOrigin::Profile("work".into()),
                path: self.profile().join("projects"),
            },
        ]
    }
    fn located(&self) -> Located {
        find(&self.roots(), &session()).unwrap()
    }
}

#[cfg(unix)]
#[test]
fn a_shared_projects_folder_leaves_the_writer_open() {
    let shared = Shared::new();
    assert!(shared.located().ambiguous);
}

#[cfg(unix)]
#[test]
fn the_launch_record_names_the_profile_without_reading_the_process() {
    let shared = Shared::new();
    let settled = settle(
        &shared.roots(),
        shared.located(),
        Some(&shared.profile()),
        || panic!("the process was read"),
    );
    assert!(!settled.ambiguous);
    assert_eq!(settled.config.profile(), Some("work"));
}

#[cfg(unix)]
#[test]
fn the_process_environment_settles_what_the_record_cannot() {
    let shared = Shared::new();
    let profile = shared.profile();
    let settled = settle(&shared.roots(), shared.located(), None, || {
        Some(ProcessConfig::Dir(profile))
    });
    assert!(!settled.ambiguous);
    assert_eq!(settled.config.profile(), Some("work"));

    let settled = settle(&shared.roots(), shared.located(), None, || {
        Some(ProcessConfig::Unset)
    });
    assert!(!settled.ambiguous);
    assert_eq!(settled.config.origin, ConfigOrigin::Default);
}

#[cfg(unix)]
#[test]
fn an_unknown_or_unreadable_folder_stays_ambiguous() {
    let shared = Shared::new();
    let elsewhere = tempfile::tempdir().unwrap();
    for process in [None, Some(ProcessConfig::Dir(elsewhere.path().to_owned()))] {
        let settled = settle(
            &shared.roots(),
            shared.located(),
            Some(elsewhere.path()),
            || process,
        );
        assert!(settled.ambiguous);
    }
}

#[test]
fn an_unambiguous_match_is_not_reread() {
    let home = Home::new();
    home.transcript(b"{}\n");
    let located = find(&home.roots(), &session()).unwrap();
    assert!(!located.ambiguous);
    let settled = settle(&home.roots(), located.clone(), None, || {
        panic!("the process was read")
    });
    assert_eq!(settled, located);
}

#[test]
fn only_the_config_variable_is_taken_from_an_environment() {
    let dir = |path: &str| Some(ProcessConfig::Dir(path.into()));
    let environ = b"HOME=/home/u\0API_KEY=secret\0CLAUDE_CONFIG_DIR=/p/one\0PATH=/bin\0";
    assert_eq!(config_in(environ), dir("/p/one"));
    assert_eq!(config_in(b"HOME=/home/u\0"), Some(ProcessConfig::Unset));
    assert_eq!(
        config_in(b"CLAUDE_CONFIG_DIR=\0"),
        Some(ProcessConfig::Unset)
    );
    // A name that only ends the same is another variable.
    assert_eq!(
        config_in(b"X_CLAUDE_CONFIG_DIR=/x\0"),
        Some(ProcessConfig::Unset)
    );
    // The last setting wins, as getenv reads it.
    assert_eq!(
        config_in(b"CLAUDE_CONFIG_DIR=/a\0CLAUDE_CONFIG_DIR=/b"),
        dir("/b")
    );
}

#[test]
fn an_empty_environment_or_a_relative_folder_says_nothing() {
    assert_eq!(config_in(b""), None);
    assert_eq!(config_in(b"CLAUDE_CONFIG_DIR=profiles/work\0"), None);
}

#[cfg(unix)]
#[test]
fn a_relative_folder_never_names_a_root() {
    let shared = Shared::new();
    let settled = settle(
        &shared.roots(),
        shared.located(),
        Some(Path::new("profiles/work")),
        || Some(ProcessConfig::Dir("profiles/work".into())),
    );
    assert!(settled.ambiguous);
}

#[test]
fn a_launch_needs_the_terminal_and_boot_it_was_started_in() {
    let socket = PathBuf::from("/run/test-launches/herdr-client.sock");
    launches::observe_boot(socket.clone(), "boot-1");
    launches::record(
        socket.clone(),
        "w9:p1".into(),
        "term_1".into(),
        "/profiles/a".into(),
    );
    launches::record(
        socket.clone(),
        "w9:p1".into(),
        "term_2".into(),
        "/profiles/b".into(),
    );
    let found = |pane: &str, terminal: &str, boot: &str| {
        launches::config_dir(&socket, pane, terminal, boot)
    };
    assert_eq!(
        found("w9:p1", "term_2", "boot-1"),
        Some(PathBuf::from("/profiles/b"))
    );
    // A pane id Herdr reused for another terminal.
    assert_eq!(found("w9:p1", "term_1", "boot-1"), None);
    assert_eq!(found("w9:p2", "term_2", "boot-1"), None);
    assert_eq!(
        launches::config_dir(Path::new("/other.sock"), "w9:p1", "term_2", "boot-1"),
        None
    );
    // The same pane and terminal ids under a restarted daemon.
    assert_eq!(found("w9:p1", "term_2", "boot-2"), None);
}

#[test]
fn a_restarted_daemon_drops_its_launches_and_stamps_new_ones() {
    let socket = PathBuf::from("/run/test-launches-boot/herdr-client.sock");
    // No window has shown the daemon: the record never matches.
    launches::record(socket.clone(), "w1:p1".into(), "t1".into(), "/a".into());
    assert_eq!(launches::config_dir(&socket, "w1:p1", "t1", "b1"), None);
    launches::observe_boot(socket.clone(), "b1");
    launches::record(socket.clone(), "w1:p1".into(), "t1".into(), "/a".into());
    assert_eq!(
        launches::config_dir(&socket, "w1:p1", "t1", "b1"),
        Some(PathBuf::from("/a"))
    );
    launches::observe_boot(socket.clone(), "b2");
    assert_eq!(launches::config_dir(&socket, "w1:p1", "t1", "b1"), None);
    launches::record(socket.clone(), "w1:p1".into(), "t1".into(), "/b".into());
    assert_eq!(
        launches::config_dir(&socket, "w1:p1", "t1", "b2"),
        Some(PathBuf::from("/b"))
    );
}

#[test]
fn launches_of_closed_panes_and_restarted_daemons_are_dropped() {
    let socket = PathBuf::from("/run/test-launches-prune/herdr-client.sock");
    let other = PathBuf::from("/run/test-launches-prune/other.sock");
    launches::observe_boot(socket.clone(), "b");
    launches::observe_boot(other.clone(), "b");
    launches::record(socket.clone(), "w1:p1".into(), "t1".into(), "/a".into());
    launches::record(socket.clone(), "w1:p2".into(), "t2".into(), "/b".into());
    launches::record(other.clone(), "w1:p1".into(), "t1".into(), "/c".into());
    launches::retain(&socket, ["w1:p2"]);
    assert_eq!(launches::config_dir(&socket, "w1:p1", "t1", "b"), None);
    assert_eq!(
        launches::config_dir(&socket, "w1:p2", "t2", "b"),
        Some(PathBuf::from("/b"))
    );
    assert_eq!(
        launches::config_dir(&other, "w1:p1", "t1", "b"),
        Some(PathBuf::from("/c"))
    );
    launches::forget(&socket);
    assert_eq!(launches::config_dir(&socket, "w1:p2", "t2", "b"), None);
}

#[test]
fn a_cwd_is_looked_up_as_given_then_as_it_resolves() {
    assert_eq!(local_keys("/no/such/dir/", None), ["/no/such/dir"]);
    assert_eq!(local_keys("/", None), ["/"]);
    #[cfg(unix)]
    {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().canonicalize().unwrap().join("real");
        fs::create_dir(&real).unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let keys = local_keys(link.to_str().unwrap(), None);
        assert_eq!(keys, [link.to_str().unwrap(), real.to_str().unwrap()]);
        // A subfolder of a checkout falls back to the checkout's root.
        let sub = real.join("src");
        fs::create_dir(&sub).unwrap();
        let keys = local_keys(sub.to_str().unwrap(), Some(&real));
        assert_eq!(keys, [sub.to_str().unwrap(), real.to_str().unwrap()]);
    }
}

#[cfg(unix)]
#[test]
fn a_symlinked_cwd_finds_its_local_servers_under_the_resolved_key() {
    use crate::claude_session::connectors::{Scope, configured, project_only};
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().canonicalize().unwrap().join("real");
    fs::create_dir(&real).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let state = dir.path().join(".claude.json");
    let body = json!({ "projects": { real.to_str().unwrap():
        { "mcpServers": { "db": { "command": "x", "env": { "TOKEN": "secret" } } } } } });
    fs::write(&state, body.to_string()).unwrap();
    let found = configured(&state, None, &format!("{}/", link.display()));
    assert_eq!(found.connectors.len(), 1);
    assert_eq!(found.connectors[0].scope, Scope::Local);

    // Without a known config folder, only the repository's own file is read.
    fs::write(
        real.join(".mcp.json"),
        r#"{"mcpServers":{"web":{"url":"u"}}}"#,
    )
    .unwrap();
    let project = project_only(Some(&real));
    assert_eq!(project.connectors.len(), 1);
    assert_eq!(project.connectors[0].scope, Scope::Project);
    assert!(project_only(None).connectors.is_empty());
}

#[test]
fn the_claude_processes_must_agree_on_their_folder() {
    use crate::claude_session::gather::{claude_processes, process_config};
    let info = json!({ "foreground_processes": [
        { "name": "node", "argv": ["node"], "pid": 7 },
        { "name": "MainThread", "argv": ["/usr/bin/claude", "--resume"], "pid": 9 },
        { "name": "claude", "argv": ["claude"], "pid": 11 },
    ] });
    assert_eq!(
        claude_processes(&info),
        [(9, "MainThread".to_owned()), (11, "claude".to_owned())]
    );
    let same = |_: u32, _: &str| Some(ProcessConfig::Dir("/p/a".into()));
    assert_eq!(
        process_config(&info, same),
        Some(ProcessConfig::Dir("/p/a".into()))
    );
    let split = |pid: u32, _: &str| {
        Some(ProcessConfig::Dir(
            if pid == 9 { "/p/a" } else { "/p/b" }.into(),
        ))
    };
    assert_eq!(process_config(&info, split), None);
    let unreadable = |pid: u32, _: &str| (pid == 9).then_some(ProcessConfig::Unset);
    assert_eq!(process_config(&info, unreadable), None);
    assert_eq!(process_config(&json!({}), same), None);
}

#[test]
fn at_most_eight_processes_are_read_and_spellings_of_one_folder_agree() {
    use crate::claude_session::gather::process_config;
    let many = json!({ "foreground_processes": (0..9)
        .map(|pid| json!({ "name": "claude", "pid": pid }))
        .collect::<Vec<_>>() });
    let mut reads = 0;
    let found = process_config(&many, |_, _| {
        reads += 1;
        Some(ProcessConfig::Unset)
    });
    assert_eq!((found, reads), (None, 0));

    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().canonicalize().unwrap();
    let two = json!({ "foreground_processes": [
        { "name": "claude", "pid": 1 }, { "name": "claude", "pid": 2 } ] });
    let spelled = |pid: u32, _: &str| {
        Some(ProcessConfig::Dir(if pid == 1 {
            real.clone()
        } else {
            real.join(".").join("..").join(real.file_name().unwrap())
        }))
    };
    assert_eq!(
        process_config(&two, spelled),
        Some(ProcessConfig::Dir(real.clone()))
    );
}

#[test]
fn a_pane_running_another_agent_has_no_claude_session() {
    use crate::claude_session::gather::{Pane, locate_pane};
    let home = Home::new();
    home.transcript(&lines(&[reply("claude-opus-5-5", 10)]));
    let codex = json!({ "agent": "codex", "agent_session": { "agent": "codex" } });
    let pane = Pane {
        cwd: Some("/work/app"),
        info: Some(&codex),
        launch: None,
    };
    assert!(matches!(
        locate_pane(&home.roots(), pane),
        Err(Error::NotClaude)
    ));
    // No agent named: the newest transcript for the folder, as a fallback.
    let shell = json!({ "pane_id": "p1" });
    let pane = Pane {
        cwd: Some("/work/app"),
        info: Some(&shell),
        launch: None,
    };
    let (located, fallback) = locate_pane(&home.roots(), pane).unwrap();
    assert!(fallback);
    assert!(located.transcript.ends_with(format!("{SESSION}.jsonl")));
}

#[cfg(unix)]
#[test]
fn an_unknown_profile_counts_only_the_projects_memory_and_skills() {
    use crate::claude_session::gather::{Pane, gather};
    let shared = Shared::new();
    let config = shared.home.path().join(".claude");
    fs::write(config.join("CLAUDE.md"), vec![b'x'; 400]).unwrap();
    fs::create_dir_all(config.join("skills/tidy")).unwrap();
    fs::write(
        config.join("skills/tidy/SKILL.md"),
        "---\nname: tidy\ndescription: keeps things tidy and neat\n---\n",
    )
    .unwrap();
    let info = json!({ "agent": "claude",
        "agent_session": { "agent": "claude", "kind": "id", "value": SESSION } });
    let cwd = shared.home.path().join("work");
    fs::create_dir_all(&cwd).unwrap();
    let pane = |launch| Pane {
        cwd: cwd.to_str(),
        info: Some(&info),
        launch,
    };

    let unknown = gather(shared.home.path(), &shared.roots(), pane(None), || None).unwrap();
    assert!(unknown.located.ambiguous);
    assert_eq!((unknown.memory, unknown.skills), ((0, 0), (0, 0)));

    let known = gather(
        shared.home.path(),
        &shared.roots(),
        pane(Some(&config)),
        || None,
    )
    .unwrap();
    assert!(!known.located.ambiguous);
    assert_eq!(known.memory, (100, 1));
    assert_eq!(known.skills.1, 1);
}

#[test]
fn a_model_id_is_cleaned_as_it_is_read() {
    use crate::claude_session::context::parse_tail;
    let long = "m".repeat(400);
    for (model, shown) in [
        (
            "claude-opus-5-5\u{1b}]0;pwned\u{7}",
            "claude-opus-5-5]0;pwned".to_owned(),
        ),
        (long.as_str(), "m".repeat(128)),
    ] {
        let tail = parse_tail(&lines(&[reply(model, 10)]));
        assert_eq!(tail.last.unwrap().model, shown);
    }
}
