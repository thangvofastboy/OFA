use super::*;
use crate::cleanup::home::{
    Dirs, Entry, Error as HomeError, Find, HOME_GROUPS, Home, Limits, Marker, Process, Running,
    Scope, measure, processes_within, scan_in, state,
};
use std::{
    ffi::OsString,
    fs::FileTimes,
    os::unix::fs::{MetadataExt, symlink},
    time::{Duration, Instant, SystemTime},
};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// A fake home, `/proc` and `/tmp` in a private temp directory; nothing
/// outside it is read.
struct Fixture {
    base: PathBuf,
    dirs: Dirs,
    home: PathBuf,
    _temp: tempfile::TempDir,
}

fn fixture() -> Fixture {
    fixture_with(&[])
}

/// A fixture whose environment also holds `vars`, with `~` standing for
/// its home folder.
fn fixture_with(vars: &[(&str, &str)]) -> Fixture {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let home = base.join("home");
    for dir in ["home", "proc", "tmp"] {
        fs::create_dir(base.join(dir)).unwrap();
    }
    let text = |value: &str| value.replace('~', home.to_str().unwrap());
    let mut pairs: Vec<(String, String)> = vec![("HOME".into(), text("~"))];
    pairs.extend(
        vars.iter()
            .map(|(name, value)| ((*name).to_owned(), text(value))),
    );
    let mut dirs = Dirs::from_env(env(&pairs)).unwrap();
    dirs.proc = base.join("proc");
    dirs.tmp = base.join("tmp");
    // Never there, so the real `/var/tmp` is not read.
    dirs.var_tmp = base.join("var_tmp");
    Fixture {
        base,
        dirs,
        home,
        _temp: temp,
    }
}

fn env(pairs: &[(String, String)]) -> impl Fn(&str) -> Option<OsString> + '_ {
    move |name| {
        pairs
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| OsString::from(value))
    }
}

fn scan_at(dirs: &Dirs, now: SystemTime) -> Home {
    scan_in(
        dirs,
        now,
        Instant::now() + Duration::from_secs(60),
        &|| false,
        &mut |_, _| {},
    )
}

fn scan(dirs: &Dirs) -> Home {
    scan_at(dirs, SystemTime::now())
}

/// A running process under the fixture's `/proc`.
fn process(dirs: &Dirs, pid: u32, comm: &str, args: &[&str]) {
    process_in(dirs, pid, comm, args, 'S');
}

/// [`process`] in `state`, as `stat` shows it.
fn process_in(dirs: &Dirs, pid: u32, comm: &str, args: &[&str], state: char) {
    let dir = dirs.proc.join(pid.to_string());
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("stat"),
        format!("{pid} ({comm}) {state} 1 {pid} {pid} 0 -1\n"),
    )
    .unwrap();
    fs::write(dir.join("comm"), format!("{comm}\n")).unwrap();
    let mut cmdline = Vec::new();
    for arg in args {
        cmdline.extend_from_slice(arg.as_bytes());
        cmdline.push(0);
    }
    fs::write(dir.join("cmdline"), cmdline).unwrap();
}

fn named<'a>(home: &'a Home, name: &str) -> Option<&'a Entry> {
    home.found.iter().find(|entry| entry.name == name)
}

fn device(path: &Path) -> u64 {
    fs::metadata(path).unwrap().dev()
}

fn set_modified(path: &Path, time: SystemTime) {
    fs::File::open(path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(time))
        .unwrap();
}

#[test]
fn the_folders_come_from_the_environment_with_their_defaults() {
    let pairs = |vars: &[(&str, &str)]| -> Vec<(String, String)> {
        vars.iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    };
    let defaults = Dirs::from_env(env(&pairs(&[("HOME", "/h")]))).unwrap();
    assert_eq!(
        defaults,
        Dirs {
            cache: "/h/.cache".into(),
            cargo: "/h/.cargo".into(),
            config: "/h/.config".into(),
            data: "/h/.local/share".into(),
            go: "/h/.cache/go-build".into(),
            gradle: "/h/.gradle".into(),
            home: "/h".into(),
            npm: "/h/.npm".into(),
            owner: rustix::process::geteuid().as_raw(),
            pip: "/h/.cache/pip".into(),
            proc: "/proc".into(),
            rustup: "/h/.rustup".into(),
            state: "/h/.local/state".into(),
            tmp: "/tmp".into(),
            var_tmp: "/var/tmp".into(),
            xauthority: None,
        }
    );
    let set = Dirs::from_env(env(&pairs(&[
        ("HOME", "/h"),
        ("XDG_CACHE_HOME", "/c"),
        ("CARGO_HOME", "/cargo"),
        ("XDG_CONFIG_HOME", "/config"),
        ("XDG_DATA_HOME", "/data"),
        ("GRADLE_USER_HOME", "/gradle"),
        ("NPM_CONFIG_CACHE", "/npm"),
    ])))
    .unwrap();
    assert_eq!(set.cache, PathBuf::from("/c"));
    // pip and Go default inside the cache folder, wherever that is.
    assert_eq!(set.go, PathBuf::from("/c/go-build"));
    assert_eq!(set.pip, PathBuf::from("/c/pip"));
    assert_eq!(set.cargo, PathBuf::from("/cargo"));
    assert_eq!(set.config, PathBuf::from("/config"));
    assert_eq!(set.data, PathBuf::from("/data"));
    assert_eq!(set.gradle, PathBuf::from("/gradle"));
    assert_eq!(set.npm, PathBuf::from("/npm"));
    let named = Dirs::from_env(env(&pairs(&[
        ("HOME", "/h"),
        ("GOCACHE", "/go"),
        ("PIP_CACHE_DIR", "/pip"),
        ("npm_config_cache", "/lower"),
        ("NPM_CONFIG_CACHE", "/upper"),
    ])))
    .unwrap();
    assert_eq!(named.go, PathBuf::from("/go"));
    assert_eq!(named.pip, PathBuf::from("/pip"));
    assert_eq!(named.npm, PathBuf::from("/lower"));
    // A relative or empty value is ignored, as the XDG rules say.
    let ignored = Dirs::from_env(env(&pairs(&[
        ("HOME", "/h"),
        ("XDG_CACHE_HOME", "relative"),
        ("CARGO_HOME", ""),
        ("GOCACHE", "off"),
    ])))
    .unwrap();
    assert_eq!(ignored, defaults);
}

#[test]
fn without_an_absolute_home_there_is_nothing_to_scan() {
    for home in [None, Some("relative"), Some("")] {
        let pairs: Vec<(String, String)> = home
            .map(|home| ("HOME".to_owned(), home.to_owned()))
            .into_iter()
            .collect();
        assert!(
            matches!(Dirs::from_env(env(&pairs)), Err(HomeError::NoHome)),
            "{home:?}"
        );
    }
}

#[test]
fn every_group_is_found_in_table_order_with_its_default_ticks() {
    let fixture = fixture();
    let home = &fixture.home;
    for path in [
        ".cargo/registry/cache/index/crate.crate",
        ".cargo/registry/src/index/crate/lib.rs",
        ".cargo/git/checkouts/repo/HEAD",
        ".npm/_cacache/index",
        ".cache/yarn/v6/package",
        ".cache/pip/http/blob",
        ".gradle/caches/modules/jar",
        ".m2/repository/org/a.jar",
        ".cache/go-build/00/blob",
        ".cache/go-build/README",
        ".cache/go-build/trim.txt",
        ".cache/thumbnails/large/a.png",
        ".cache/fontconfig/a.cache",
        ".cache/mesa_shader_cache/index",
        ".cache/google-chrome/Default/Cache/data",
        ".cache/mozilla/firefox/abc.default/cache2/entries",
        ".cache/chromium/Default/Cache/data",
        ".cache/huggingface/model.bin",
        ".local/share/Trash/files/old.txt",
        ".local/share/Trash/info/old.txt.trashinfo",
        ".config/Code/Cache/data",
        ".config/Code/CachedData/data",
        ".config/Code/CachedExtensionVSIXs/a.vsix",
        ".config/Code/logs/main.log",
        ".config/Code/User/settings.json",
        ".cache/JetBrains/IntelliJIdea2024.1/caches/index",
        ".cache/JetBrains/IntelliJIdea2024.1/log/idea.log",
        ".claude/shell-snapshots/snapshot.sh",
        ".claude/debug/session.txt",
        ".claude/projects/p/s.jsonl",
    ] {
        touch(home, path);
    }
    // Claude Code's files are old only from a week on.
    let found = scan_at(&fixture.dirs, SystemTime::now() + 8 * DAY);
    let shown: Vec<(ItemKind, &str, bool)> = found
        .found
        .iter()
        .map(|entry| (entry.kind, entry.name.as_str(), entry.ticked))
        .collect();
    assert_eq!(
        shown,
        vec![
            (ItemKind::DevCache, "cargo registry cache", true),
            (ItemKind::DevCache, "cargo registry sources", true),
            (ItemKind::DevCache, "cargo git checkouts", true),
            (ItemKind::DevCache, "npm", true),
            (ItemKind::DevCache, "yarn", true),
            (ItemKind::DevCache, "pip", true),
            (ItemKind::DevCache, "gradle", true),
            (ItemKind::DevCache, "maven", false),
            (ItemKind::DevCache, "go", true),
            (ItemKind::AppCache, "thumbnails", true),
            (ItemKind::AppCache, "fontconfig", true),
            (ItemKind::AppCache, "mesa_shader_cache", true),
            (ItemKind::AppCache, "Chrome (Default)", true),
            (ItemKind::AppCache, "Firefox (abc.default)", true),
            (ItemKind::AppCache, "Chromium (Default)", true),
            // Not on the allowlist: listed, never ticked.
            (ItemKind::AppCache, "huggingface", false),
            (ItemKind::Trash, "", false),
            (ItemKind::IdeCache, "VS Code Cache", true),
            (ItemKind::IdeCache, "VS Code CachedData", true),
            (ItemKind::IdeCache, "VS Code CachedExtensionVSIXs", true),
            (ItemKind::IdeCache, "VS Code logs", true),
            (
                ItemKind::IdeCache,
                "JetBrains caches (IntelliJIdea2024.1)",
                true
            ),
            (
                ItemKind::IdeCache,
                "JetBrains logs (IntelliJIdea2024.1)",
                true
            ),
            (ItemKind::IdeCache, "Claude Code shell snapshots", true),
            (ItemKind::IdeCache, "Claude Code debug logs", true),
        ]
    );
    assert!(found.failed.is_empty(), "{:?}", found.failed);
    let device = device(home);
    for entry in &found.found {
        assert_eq!(entry.id.dev, device, "{entry:?}");
        assert_eq!(entry.root_id.dev, device, "{entry:?}");
        assert_eq!(entry.id.ino, fs::metadata(&entry.path).unwrap().ino());
        assert_eq!(entry.root_id.ino, fs::metadata(&entry.root).unwrap().ino());
        assert!(entry.path.starts_with(&entry.root) && entry.path != entry.root);
        assert!(entry.size.bytes() > 0, "{entry:?}");
    }
    let npm = named(&found, "npm").unwrap();
    assert_eq!(npm.path, home.join(".npm/_cacache"));
    assert_eq!(npm.root, home.join(".npm"));
    assert_eq!(npm.scope, Scope::Whole);
    // A cache folder the environment names is the entry, under its parent.
    let pip = named(&found, "pip").unwrap();
    assert_eq!(pip.path, home.join(".cache/pip"));
    assert_eq!(pip.root, home.join(".cache"));
    let trash = named(&found, "").unwrap();
    assert_eq!(trash.path, home.join(".local/share/Trash"));
    assert_eq!(trash.root, home.join(".local/share"));
    assert_eq!(trash.scope, Scope::Trash);
    assert_eq!(
        named(&found, "Claude Code debug logs").unwrap().scope,
        Scope::OldFiles
    );
    // Its command-line line and its reference name it the same way.
    let line = npm.line();
    assert_eq!((line.kind, line.name.as_str()), (ItemKind::DevCache, "npm"));
    let reference = ItemRef::from(&Target::Home(npm.clone()));
    assert_eq!(
        (reference.kind, reference.name),
        (ItemKind::DevCache, "npm".into())
    );
}

#[test]
fn a_running_tool_leaves_its_caches_unticked_but_plain_node_does_not() {
    let fixture = fixture();
    for path in [
        ".cargo/registry/cache/a",
        ".npm/_cacache/a",
        ".cache/pip/wheels/a",
        ".config/Code/Cache/a",
        ".cache/JetBrains/Idea/caches/a",
        ".gradle/caches/a",
    ] {
        touch(&fixture.home, path);
    }
    let dirs = &fixture.dirs;
    process(dirs, 10, "node", &["node", "/usr/lib/claude-code/cli.js"]);
    let ticked = |home: &Home, name: &str| named(home, name).unwrap().ticked;
    let quiet = scan(dirs);
    for name in [
        "cargo registry cache",
        "npm",
        "pip",
        "VS Code Cache",
        "JetBrains caches (Idea)",
        "gradle",
    ] {
        assert!(ticked(&quiet, name), "{name}");
    }
    process(dirs, 11, "rustc", &["rustc", "--crate-name", "x"]);
    process(
        dirs,
        12,
        "node",
        &["node", "/usr/lib/node_modules/npm/bin/npm-cli.js", "ci"],
    );
    process(
        dirs,
        13,
        "code",
        &["/usr/share/code/code", "--type=renderer"],
    );
    process(
        dirs,
        14,
        "java",
        &["java", "-cp", "x", "com.intellij.idea.Main"],
    );
    process(
        dirs,
        15,
        "java",
        &["java", "org.gradle.launcher.daemon.bootstrap.GradleDaemon"],
    );
    let busy = scan(dirs);
    for name in [
        "cargo registry cache",
        "npm",
        "VS Code Cache",
        "JetBrains caches (Idea)",
        "gradle",
    ] {
        assert!(!ticked(&busy, name), "{name}");
    }
    assert!(ticked(&busy, "pip"));
}

#[test]
fn a_program_matches_by_its_name_or_an_arguments_file_name() {
    let process = |comm: &str, args: &[&str]| Process {
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        comm: comm.to_owned(),
        cwd: None,
    };
    let npm_cli = process(
        "node",
        &["node", "/usr/lib/node_modules/npm/bin/npm-cli.js"],
    );
    assert!(Running::Program("npm-cli.js").matches(&npm_cli));
    assert!(!Running::Program("npm").matches(&npm_cli));
    assert!(!Running::Program("npm").matches(&process("node", &["node", "/x/cli.js"])));
    assert!(Running::Program("npm").matches(&process("npm", &[])));
    assert!(Running::Program("yarn").matches(&process("node", &["node", "/usr/bin/yarn"])));
    assert!(!Running::Program("go").matches(&process("gopls", &["gopls", "serve"])));
    let gradle = process(
        "java",
        &["java", "org.gradle.launcher.daemon.bootstrap.GradleDaemon"],
    );
    assert!(Running::Contains("GradleDaemon").matches(&gradle));
    assert!(!Running::Contains("com.intellij").matches(&gradle));
    // npm 7 and later retitle themselves, spaces and all.
    let retitled = process("npm install foo", &["npm install foo"]);
    assert!(Running::Program("npm").matches(&retitled));
    assert!(!Running::Program("install").matches(&retitled));
    let running = |name: &str, process: &Process| {
        HOME_GROUPS
            .iter()
            .flat_map(|group| group.iter())
            .find(|source| source.name == name)
            .unwrap()
            .running
            .iter()
            .any(|program| program.matches(process))
    };
    let maven = process(
        "java",
        &["java", "org.codehaus.plexus.classworlds.launcher.Launcher"],
    );
    assert!(running("maven", &maven));
    for launcher in ["/opt/idea/bin/idea", "pycharm", "rustrover", "clion"] {
        assert!(
            running("JetBrains caches", &process("x", &[launcher])),
            "{launcher}"
        );
    }
}

#[test]
fn a_process_in_uninterruptible_sleep_counts_by_name_without_its_command_line() {
    assert_eq!(state(b"12 (cargo) R 1 2"), Some(b'R'));
    assert_eq!(state(b"12 (a) b) D 1 2"), Some(b'D'));
    assert_eq!(state(b"12 (cargo"), None);
    let fixture = fixture();
    touch(&fixture.home, ".cargo/registry/cache/a");
    let dirs = &fixture.dirs;
    process_in(dirs, 1, "cargo", &["cargo", "build"], 'D');
    let all = processes_within(&dirs.proc, 100, &|| false);
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].comm.as_str(), all[0].args.len()), ("cargo", 0));
    assert!(processes_within(&dirs.proc, 100, &|| true).is_empty());
    let found = scan(dirs);
    assert!(!named(&found, "cargo registry cache").unwrap().ticked);
}

#[test]
fn processes_are_read_from_proc_up_to_the_bound() {
    let fixture = fixture();
    let dirs = &fixture.dirs;
    process(dirs, 1, "cargo", &["cargo", "build"]);
    process(dirs, 2, "rustc", &["rustc"]);
    process(dirs, 3, "go", &["go", "test"]);
    // Not a process: only numeric folders are.
    process(dirs, 4, "x", &["x"]);
    fs::rename(dirs.proc.join("4"), dirs.proc.join("self-ish")).unwrap();
    // A process that ended while being read is left out.
    fs::create_dir(dirs.proc.join("5")).unwrap();
    let mut all = processes_within(&dirs.proc, 100, &|| false);
    all.sort_by(|left, right| left.comm.cmp(&right.comm));
    assert_eq!(
        all,
        vec![
            Process {
                args: vec!["cargo".into(), "build".into()],
                comm: "cargo".into(),
                cwd: None,
            },
            Process {
                args: vec!["go".into(), "test".into()],
                comm: "go".into(),
                cwd: None,
            },
            Process {
                args: vec!["rustc".into()],
                comm: "rustc".into(),
                cwd: None,
            },
        ]
    );
    assert!(processes_within(&dirs.proc, 2, &|| false).len() <= 2);
    assert!(processes_within(&fixture.base.join("missing"), 100, &|| false).is_empty());
}

#[test]
fn a_linked_group_root_is_followed_but_a_linked_entry_never_is() {
    let fixture = fixture();
    let elsewhere = fixture.base.join("disk/cache");
    touch(&elsewhere, "thumbnails/a.png");
    touch(&elsewhere, "real-fontconfig/a.cache");
    touch(&elsewhere, "linked-jetbrains/Idea/caches/a");
    symlink(&elsewhere, fixture.home.join(".cache")).unwrap();
    symlink(
        elsewhere.join("real-fontconfig"),
        elsewhere.join("fontconfig"),
    )
    .unwrap();
    symlink(
        elsewhere.join("linked-jetbrains"),
        elsewhere.join("JetBrains"),
    )
    .unwrap();
    let found = scan(&fixture.dirs);
    let thumbnails = named(&found, "thumbnails").unwrap();
    assert_eq!(thumbnails.root, elsewhere);
    assert_eq!(thumbnails.path, elsewhere.join("thumbnails"));
    assert!(named(&found, "fontconfig").is_none());
    assert!(named(&found, "JetBrains caches (Idea)").is_none());
    for entry in &found.found {
        assert!(
            !fs::symlink_metadata(&entry.path)
                .unwrap()
                .file_type()
                .is_symlink(),
            "{entry:?}"
        );
        assert_eq!(fs::canonicalize(&entry.path).unwrap(), entry.path);
    }
}

#[test]
fn a_cache_named_as_the_home_folder_or_a_group_root_is_never_offered() {
    let fixture = fixture_with(&[("PIP_CACHE_DIR", "~"), ("GOCACHE", "~/.cache")]);
    touch(&fixture.home, "notes.txt");
    touch(&fixture.home, ".cache/thumbnails/a.png");
    let found = scan(&fixture.dirs);
    assert!(named(&found, "pip").is_none());
    assert!(named(&found, "go").is_none());
    for entry in &found.found {
        assert!(!fixture.home.starts_with(&entry.path), "{entry:?}");
    }
    assert!(named(&found, "thumbnails").is_some());
}

#[test]
fn hard_links_count_once_and_an_empty_cache_is_not_offered() {
    let fixture = fixture();
    let cache = fixture.home.join(".npm/_cacache");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("a"), vec![7u8; 64 * 1024]).unwrap();
    fs::hard_link(cache.join("a"), cache.join("b")).unwrap();
    fs::create_dir_all(fixture.home.join(".cache/yarn")).unwrap();
    let found = scan(&fixture.dirs);
    let one = fs::metadata(cache.join("a")).unwrap().blocks() * 512;
    assert_eq!(named(&found, "npm").unwrap().size, CacheSize::Exact(one));
    assert!(named(&found, "yarn").is_none());
}

#[test]
fn a_walk_stops_at_another_device_and_at_its_budget() {
    let fixture = fixture();
    touch(&fixture.home, "tree/a/1");
    touch(&fixture.home, "tree/a/2");
    let tree = fixture.home.join("tree");
    let limits = |entries| Limits {
        deadline: Instant::now() + Duration::from_secs(60),
        entries,
    };
    let full = measure([&tree], device(&tree), limits(100), &|| false);
    assert!(full.complete && full.bytes > 0 && !full.special);
    // A tree on another device is neither counted nor entered.
    let other = measure([&tree], device(&tree) ^ 1, limits(100), &|| false);
    assert!(!other.complete);
    assert_eq!(other.bytes, 0);
    let cut = measure([&tree], device(&tree), limits(2), &|| false);
    assert!(!cut.complete);
    assert!(matches!(cut.size(), CacheSize::AtLeast(_)));
    let cancelled = measure([&tree], device(&tree), limits(100), &|| true);
    assert!(!cancelled.complete);
}

#[test]
fn claude_code_files_count_only_once_a_week_old() {
    let fixture = fixture();
    let dir = fixture.home.join(".claude/debug");
    touch(&dir, "old.txt");
    touch(&dir, "new.txt");
    touch(&dir, "folder/inside.txt");
    symlink(dir.join("old.txt"), dir.join("latest")).unwrap();
    let real = SystemTime::now();
    set_modified(&dir.join("new.txt"), real + 2 * DAY);
    let found = scan_at(&fixture.dirs, real + 8 * DAY);
    let old = fs::metadata(dir.join("old.txt")).unwrap().blocks() * 512;
    let entry = named(&found, "Claude Code debug logs").unwrap();
    assert_eq!(entry.size, CacheSize::Exact(old));
    // Nothing a week old yet: nothing to offer.
    assert!(named(&scan_at(&fixture.dirs, real), "Claude Code debug logs").is_none());
}

#[test]
fn progress_counts_the_groups_and_cancelling_stops_the_scan() {
    let fixture = fixture();
    touch(&fixture.home, ".npm/_cacache/a");
    let mut steps = Vec::new();
    scan_in(
        &fixture.dirs,
        SystemTime::now(),
        Instant::now() + Duration::from_secs(60),
        &|| false,
        &mut |done, total| steps.push((done, total)),
    );
    let total = HOME_GROUPS.len();
    assert_eq!(
        steps,
        (0..total).map(|done| (done, total)).collect::<Vec<_>>()
    );
    let mut heard = false;
    let cancelled = scan_in(
        &fixture.dirs,
        SystemTime::now(),
        Instant::now() + Duration::from_secs(60),
        &|| true,
        &mut |_, _| heard = true,
    );
    assert!(cancelled.found.is_empty() && !heard);
}

#[test]
fn the_table_names_each_entry_once_with_relative_paths_and_unticks_what_holds_data() {
    let sources: Vec<_> = HOME_GROUPS.iter().flat_map(|group| group.iter()).collect();
    for (index, source) in sources.iter().enumerate() {
        assert!(
            !sources[..index]
                .iter()
                .any(|other| other.kind == source.kind && other.name == source.name),
            "{source:?} twice"
        );
        if let Find::At(path) = source.find {
            assert!(
                path.split('/')
                    .all(|part| !part.is_empty() && part != "." && part != ".."),
                "{path}"
            );
        }
        if matches!(source.find, Find::Others | Find::Temp)
            || matches!(source.scope, Scope::Temp | Scope::Trash)
        {
            assert!(!source.ticked, "{source:?}");
        }
    }
}

#[test]
fn a_group_root_that_is_or_holds_the_home_folder_is_refused() {
    for (name, value) in [
        ("XDG_CACHE_HOME", "~"),
        ("XDG_CONFIG_HOME", "~"),
        ("XDG_CACHE_HOME", "/"),
    ] {
        let fixture = fixture_with(&[(name, value)]);
        touch(&fixture.home, "Documents/thesis.tex");
        touch(&fixture.home, "Code/Cache/data");
        touch(&fixture.home, "thumbnails/a.png");
        touch(&fixture.home, ".m2/repository/a.jar");
        let found = scan(&fixture.dirs);
        let refused: Vec<&Path> = found
            .failed
            .iter()
            .filter_map(|error| match error {
                HomeError::RootHoldsHome { root } => Some(root.as_path()),
                _ => None,
            })
            .collect();
        assert!(!refused.is_empty(), "{name}={value}: {:?}", found.failed);
        assert!(
            found
                .found
                .iter()
                .all(|entry| matches!(entry.kind, ItemKind::DevCache)),
            "{name}={value}: {:?}",
            found.found
        );
        // What lives under the home folder by its own name still is found.
        assert!(named(&found, "maven").is_some(), "{name}={value}");
    }
}

#[test]
fn a_named_pip_or_go_cache_starts_ticked_only_with_its_markers() {
    let fixture = fixture_with(&[
        ("PIP_CACHE_DIR", "~/caches/pip-here"),
        ("GOCACHE", "~/caches/go-here"),
    ]);
    touch(&fixture.home, "caches/pip-here/selfcheck.json");
    touch(&fixture.home, "caches/go-here/README");
    touch(&fixture.home, "caches/go-here/00/blob");
    let ticked = |name: &str| {
        let found = scan(&fixture.dirs);
        named(&found, name).unwrap().ticked
    };
    assert!(!ticked("pip"));
    assert!(!ticked("go"));
    touch(&fixture.home, "caches/pip-here/http-v2/blob");
    touch(&fixture.home, "caches/go-here/trim.txt");
    assert!(ticked("pip"));
    assert!(ticked("go"));
    let markers: Vec<Marker> = HOME_GROUPS
        .iter()
        .flat_map(|group| group.iter())
        .filter(|source| source.find == Find::Itself)
        .map(|source| source.marker)
        .collect();
    assert!(!markers.is_empty() && !markers.contains(&Marker::None));
}

#[test]
fn a_running_retitled_npm_or_jetbrains_launcher_unticks_its_cache() {
    let fixture = fixture();
    touch(&fixture.home, ".npm/_cacache/a");
    touch(&fixture.home, ".cache/JetBrains/PyCharm/caches/a");
    let dirs = &fixture.dirs;
    process(dirs, 1, "npm install foo", &["npm install foo"]);
    process(dirs, 2, "pycharm", &["/opt/pycharm/bin/pycharm"]);
    let found = scan(dirs);
    assert!(!named(&found, "npm").unwrap().ticked);
    assert!(!named(&found, "JetBrains caches (PyCharm)").unwrap().ticked);
}

#[test]
fn an_entry_whose_size_cannot_be_read_is_offered_and_marks_the_group_incomplete() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let fixture = fixture();
    let cache = fixture.home.join(".npm/_cacache");
    touch(&cache, "a");
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o000)).unwrap();
    let found = scan(&fixture.dirs);
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(named(&found, "npm").unwrap().size, CacheSize::AtLeast(0));
    assert_eq!(found.incomplete, vec![cache]);
}

#[test]
fn a_named_go_cache_right_in_the_home_folder_is_offered() {
    let fixture = fixture_with(&[("GOCACHE", "~/.gocache")]);
    for path in [".gocache/README", ".gocache/trim.txt", ".gocache/00/blob"] {
        touch(&fixture.home, path);
    }
    let found = scan(&fixture.dirs);
    let go = named(&found, "go").unwrap();
    assert!(go.ticked);
    assert_eq!(go.path, fixture.home.join(".gocache"));
    assert!(found.failed.is_empty(), "{:?}", found.failed);
    assert!(found.incomplete.is_empty(), "{:?}", found.incomplete);
}

#[test]
fn a_named_cache_of_another_user_is_offered_unticked() {
    let mut fixture = fixture_with(&[("GOCACHE", "~/.gocache")]);
    for path in [".gocache/README", ".gocache/trim.txt", ".gocache/00/blob"] {
        touch(&fixture.home, path);
    }
    fixture.dirs.owner = fixture.dirs.owner.wrapping_add(1);
    let found = scan(&fixture.dirs);
    assert!(!named(&found, "go").unwrap().ticked);
    // A cache in a group's own folder is never another user's to tick.
    touch(&fixture.home, ".npm/_cacache/a");
    assert!(named(&scan(&fixture.dirs), "npm").unwrap().ticked);
}
