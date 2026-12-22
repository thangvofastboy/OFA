//! The home rows for dev tool caches, app caches, temp files and logs, and
//! the folders the environment names for them.
use super::*;
use crate::cleanup::{
    FreedGroup,
    home::{Dirs, Entry, Home, Scope, scan_in},
};
use std::{
    ffi::OsString,
    os::unix::fs::symlink,
    time::{Duration, Instant, SystemTime},
};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// A fake home, `/proc`, `/tmp` and `/var/tmp` in a private temp
/// directory; nothing outside it is read.
struct Fixture {
    base: PathBuf,
    dirs: Dirs,
    home: PathBuf,
    _temp: tempfile::TempDir,
}

/// A fixture whose environment also holds `vars`, with `~` standing for
/// its home folder.
fn fixture_with(vars: &[(&str, &str)]) -> Fixture {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let home = base.join("home");
    for dir in ["home", "proc", "tmp", "var_tmp"] {
        fs::create_dir(base.join(dir)).unwrap();
    }
    let text = |value: &str| OsString::from(value.replace('~', home.to_str().unwrap()));
    let mut dirs = Dirs::from_env(|name| {
        if name == "HOME" {
            return Some(text("~"));
        }
        vars.iter()
            .find(|(known, _)| *known == name)
            .map(|(_, value)| text(value))
    })
    .unwrap();
    dirs.proc = base.join("proc");
    dirs.tmp = base.join("tmp");
    dirs.var_tmp = base.join("var_tmp");
    Fixture {
        base,
        dirs,
        home,
        _temp: temp,
    }
}

fn fixture() -> Fixture {
    fixture_with(&[])
}

/// The scan a week and a day from now, so every file touched now is old.
fn scan(dirs: &Dirs) -> Home {
    scan_in(
        dirs,
        SystemTime::now() + 8 * DAY,
        Instant::now() + Duration::from_secs(60),
        &|| false,
        &mut |_, _| {},
    )
}

fn named<'a>(home: &'a Home, name: &str) -> Option<&'a Entry> {
    home.found.iter().find(|entry| entry.name == name)
}

/// A running process under the fixture's `/proc`.
fn process(dirs: &Dirs, pid: u32, comm: &str, args: &[&str]) {
    let dir = dirs.proc.join(pid.to_string());
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("stat"),
        format!("{pid} ({comm}) S 1 {pid} {pid} 0 -1\n"),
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

/// Every new row's files, each with what makes it start ticked.
const NEW_ROWS: &[&str] = &[
    ".local/share/pnpm/store/v10/files/00/a",
    ".cache/pnpm/metadata/registry.npmjs.org/a.json",
    ".cache/uv/CACHEDIR.TAG",
    ".cache/uv/wheels-v5/a.whl",
    ".cache/pypoetry/cache/repositories/pypi/a",
    ".cache/pypoetry/artifacts/00/a.whl",
    ".cache/pypoetry/virtualenvs/app-py3.12/pyvenv.cfg",
    ".cache/composer/repo/packagist.org/a.json",
    ".cache/ccache/0/a",
    ".cache/sccache/0/a",
    ".cache/ms-playwright/chromium-1140/chrome",
    ".cache/Cypress/13.6.0/Cypress/Cypress",
    ".var/app/com.example.App/cache/a",
    ".var/app/com.example.App/data/keep",
    ".xsession-errors.old",
    ".xsession-errors",
    ".local/state/goose/logs/old.log",
    ".local/state/nvim/log/lsp.log",
    ".local/state/wireplumber/stream-properties",
];

#[test]
fn every_new_row_is_found_at_its_path_with_its_kind_scope_and_tick() {
    let fixture = fixture();
    let home = &fixture.home;
    for path in NEW_ROWS {
        touch(home, path);
    }
    touch(&fixture.dirs.var_tmp, "build-1234/out.o");
    let found = scan(&fixture.dirs);
    assert!(found.failed.is_empty(), "{:?}", found.failed);
    let var_tmp_entry = fixture.dirs.var_tmp.join("build-1234");
    let var_tmp_name = var_tmp_entry.to_string_lossy().into_owned();
    let expected: Vec<(ItemKind, &str, PathBuf, Scope, bool)> = vec![
        (
            ItemKind::DevCache,
            "pnpm store",
            home.join(".local/share/pnpm/store"),
            Scope::Whole,
            false,
        ),
        (
            ItemKind::DevCache,
            "pnpm metadata",
            home.join(".cache/pnpm"),
            Scope::Whole,
            true,
        ),
        (
            ItemKind::DevCache,
            "uv",
            home.join(".cache/uv"),
            Scope::Whole,
            true,
        ),
        (
            ItemKind::DevCache,
            "poetry cache",
            home.join(".cache/pypoetry/cache"),
            Scope::Whole,
            true,
        ),
        (
            ItemKind::DevCache,
            "poetry artifacts",
            home.join(".cache/pypoetry/artifacts"),
            Scope::Whole,
            true,
        ),
        (
            ItemKind::DevCache,
            "composer",
            home.join(".cache/composer"),
            Scope::Whole,
            true,
        ),
        (
            ItemKind::DevCache,
            "ccache",
            home.join(".cache/ccache"),
            Scope::Whole,
            false,
        ),
        (
            ItemKind::DevCache,
            "sccache",
            home.join(".cache/sccache"),
            Scope::Whole,
            false,
        ),
        (
            ItemKind::DevCache,
            "Playwright browsers",
            home.join(".cache/ms-playwright"),
            Scope::Whole,
            false,
        ),
        (
            ItemKind::DevCache,
            "Cypress",
            home.join(".cache/Cypress"),
            Scope::Whole,
            false,
        ),
        (
            ItemKind::AppCache,
            "flatpak cache (com.example.App)",
            home.join(".var/app/com.example.App/cache"),
            Scope::Whole,
            false,
        ),
        (
            ItemKind::TempEntry,
            var_tmp_name.as_str(),
            var_tmp_entry.clone(),
            Scope::Temp,
            false,
        ),
        (
            ItemKind::UserLog,
            "~/.xsession-errors.old",
            home.join(".xsession-errors.old"),
            Scope::Whole,
            false,
        ),
        (
            ItemKind::UserLog,
            "state log (nvim)",
            home.join(".local/state/nvim/log"),
            Scope::OldFiles,
            false,
        ),
        (
            ItemKind::UserLog,
            "state logs (goose)",
            home.join(".local/state/goose/logs"),
            Scope::OldFiles,
            false,
        ),
    ];
    let shown: Vec<(ItemKind, &str, PathBuf, Scope, bool)> = found
        .found
        .iter()
        .map(|entry| {
            (
                entry.kind,
                entry.name.as_str(),
                entry.path.clone(),
                entry.scope,
                entry.ticked,
            )
        })
        .collect();
    assert_eq!(shown, expected);
    for entry in &found.found {
        assert!(entry.path.starts_with(&fixture.base), "{entry:?}");
        assert!(entry.size.bytes() > 0, "{entry:?}");
    }
}

#[test]
fn only_the_user_logs_land_in_the_logs_group_after_temp_files() {
    let fixture = fixture();
    for path in NEW_ROWS {
        touch(&fixture.home, path);
    }
    touch(&fixture.home, ".local/share/Trash/files/a");
    touch(&fixture.home, ".config/Code/logs/main.log");
    let found = scan(&fixture.dirs);
    let logs: Vec<&str> = found
        .found
        .iter()
        .filter(|entry| FreedGroup::from(entry.kind) == FreedGroup::Logs)
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(
        logs,
        [
            "~/.xsession-errors.old",
            "state log (nvim)",
            "state logs (goose)"
        ]
    );
    // Logs come after the Trash and before the IDE caches, as shown.
    let index = |kind: ItemKind| found.found.iter().position(|entry| entry.kind == kind);
    let logs = index(ItemKind::UserLog).unwrap();
    assert!(index(ItemKind::Trash).unwrap() < logs);
    assert!(logs < index(ItemKind::IdeCache).unwrap());
}

#[test]
fn what_no_row_names_is_never_offered() {
    let fixture = fixture();
    for path in NEW_ROWS {
        touch(&fixture.home, path);
    }
    let found = scan(&fixture.dirs);
    let home = &fixture.home;
    for kept in [
        // Poetry's environments hold what the user installed.
        home.join(".cache/pypoetry"),
        home.join(".cache/pypoetry/virtualenvs"),
        home.join(".local/share/pnpm"),
        home.join(".var/app/com.example.App"),
        home.join(".var/app/com.example.App/data"),
        // The live session log is written to while the session runs.
        home.join(".xsession-errors"),
        home.join(".local/state"),
        home.join(".local/state/wireplumber"),
    ] {
        assert!(
            found
                .found
                .iter()
                .all(|entry| entry.path != kept && !kept.starts_with(&entry.path)),
            "{}: {:?}",
            kept.display(),
            found.found
        );
    }
}

#[test]
fn a_linked_or_regular_file_where_a_folder_belongs_is_not_offered() {
    let fixture = fixture();
    let home = &fixture.home;
    touch(home, "elsewhere/session.log");
    symlink(
        home.join("elsewhere/session.log"),
        home.join(".xsession-errors.old"),
    )
    .unwrap();
    touch(home, "elsewhere/logs/a.log");
    fs::create_dir_all(home.join(".local/state/linked")).unwrap();
    symlink(
        home.join("elsewhere/logs"),
        home.join(".local/state/linked/logs"),
    )
    .unwrap();
    // Neovim's `log` is a file, not a folder of logs.
    touch(home, ".local/state/nvim/log");
    let found = scan(&fixture.dirs);
    assert!(found.found.is_empty(), "{:?}", found.found);
    assert!(found.incomplete.is_empty(), "{:?}", found.incomplete);
}

#[test]
fn a_running_tool_leaves_its_new_cache_unticked() {
    let fixture = fixture();
    for path in NEW_ROWS {
        touch(&fixture.home, path);
    }
    let dirs = &fixture.dirs;
    let ticked = |home: &Home, name: &str| named(home, name).unwrap().ticked;
    let quiet = scan(dirs);
    for name in ["pnpm metadata", "uv", "poetry cache", "composer"] {
        assert!(ticked(&quiet, name), "{name}");
    }
    process(
        dirs,
        1,
        "node",
        &["node", "/usr/lib/node_modules/pnpm/bin/pnpm.cjs"],
    );
    process(dirs, 2, "uv", &["uv", "pip", "install"]);
    process(
        dirs,
        3,
        "python3",
        &["python3", "/home/u/.local/bin/poetry"],
    );
    process(dirs, 4, "php", &["php", "/usr/bin/composer", "install"]);
    let busy = scan(dirs);
    for name in [
        "pnpm metadata",
        "uv",
        "poetry cache",
        "poetry artifacts",
        "composer",
    ] {
        assert!(!ticked(&busy, name), "{name}");
    }
}

#[test]
fn a_new_cache_without_its_marker_starts_unticked() {
    let fixture = fixture();
    let home = &fixture.home;
    touch(home, ".cache/uv/wheels-v5/a.whl");
    touch(home, ".cache/composer/vcs/a");
    let found = scan(&fixture.dirs);
    assert!(!named(&found, "uv").unwrap().ticked);
    assert!(!named(&found, "composer").unwrap().ticked);
    touch(home, ".cache/uv/CACHEDIR.TAG");
    touch(home, ".cache/composer/files/a.zip");
    let found = scan(&fixture.dirs);
    assert!(named(&found, "uv").unwrap().ticked);
    assert!(named(&found, "composer").unwrap().ticked);
}

#[test]
fn the_new_folders_come_from_the_environment_with_their_defaults() {
    let get = |vars: &'static [(&'static str, &'static str)]| {
        Dirs::from_env(move |name| {
            vars.iter()
                .find(|(known, _)| *known == name)
                .map(|(_, value)| OsString::from(value))
        })
        .unwrap()
    };
    let defaults = get(&[("HOME", "/h")]);
    assert_eq!(defaults.rustup, PathBuf::from("/h/.rustup"));
    assert_eq!(defaults.state, PathBuf::from("/h/.local/state"));
    assert_eq!(defaults.var_tmp, PathBuf::from("/var/tmp"));
    let set = get(&[
        ("HOME", "/h"),
        ("RUSTUP_HOME", "/rustup"),
        ("XDG_STATE_HOME", "/state"),
    ]);
    assert_eq!(set.rustup, PathBuf::from("/rustup"));
    assert_eq!(set.state, PathBuf::from("/state"));
    // A relative value is ignored, as the XDG rules say.
    let relative = get(&[
        ("HOME", "/h"),
        ("RUSTUP_HOME", "rustup"),
        ("XDG_STATE_HOME", "state"),
    ]);
    assert_eq!(relative, defaults);
}

#[test]
fn a_cache_that_is_or_holds_a_new_protected_folder_is_not_offered() {
    for vars in [
        [("RUSTUP_HOME", "~/.cache/uv")],
        [("RUSTUP_HOME", "~/.cache/uv/toolchains")],
        [("XDG_STATE_HOME", "~/.cache/composer")],
        [("XDG_STATE_HOME", "~/.cache/composer/state")],
    ] {
        let fixture = fixture_with(&vars);
        let home = &fixture.home;
        for path in NEW_ROWS {
            touch(home, path);
        }
        touch(home, ".cache/uv/toolchains/stable/bin/rustc");
        touch(home, ".cache/composer/state/a");
        let found = scan(&fixture.dirs);
        let uv = named(&found, "uv");
        let composer = named(&found, "composer");
        match vars[0].0 {
            "RUSTUP_HOME" => assert!(uv.is_none() && composer.is_some(), "{vars:?}"),
            _ => assert!(composer.is_none() && uv.is_some(), "{vars:?}"),
        }
    }
    // The same for the `/var/tmp` this scan reads.
    let mut fixture = fixture();
    for path in NEW_ROWS {
        touch(&fixture.home, path);
    }
    fixture.dirs.var_tmp = fixture.home.join(".cache/ccache/0");
    let found = scan(&fixture.dirs);
    assert!(named(&found, "ccache").is_none(), "{:?}", found.found);
    assert!(named(&found, "sccache").is_some());
}

#[test]
fn only_the_toolchains_rustup_does_not_keep_are_offered_unticked() {
    let fixture = fixture();
    let rustup = fixture.home.join(".rustup");
    for toolchain in [
        "1.99.0-x86_64-unknown-linux-gnu",
        "stable-x86_64-unknown-linux-gnu",
    ] {
        touch(&rustup, &format!("toolchains/{toolchain}/bin/rustc"));
    }
    fs::write(
        rustup.join("settings.toml"),
        "default_toolchain = \"stable-x86_64-unknown-linux-gnu\"\n",
    )
    .unwrap();
    let found = scan(&fixture.dirs);
    let toolchains: Vec<(&str, &Path, ItemKind, bool)> = found
        .found
        .iter()
        .filter(|entry| entry.scope == Scope::Toolchain)
        .map(|entry| {
            (
                entry.name.as_str(),
                entry.path.as_path(),
                entry.kind,
                entry.ticked,
            )
        })
        .collect();
    let old = rustup.join("toolchains/1.99.0-x86_64-unknown-linux-gnu");
    assert_eq!(
        toolchains,
        [(
            "Rust toolchain 1.99.0-x86_64-unknown-linux-gnu",
            old.as_path(),
            ItemKind::DevCache,
            false
        )]
    );
    // Without the settings, rustup's default is unknown, so none is offered.
    fs::remove_file(rustup.join("settings.toml")).unwrap();
    let found = scan(&fixture.dirs);
    assert!(
        found
            .found
            .iter()
            .all(|entry| entry.scope != Scope::Toolchain)
    );
}

#[test]
fn the_trash_of_another_local_mount_is_offered_but_not_the_home_mounts() {
    let fixture = fixture();
    let usb = fixture.base.join("usb");
    let owner = fixture.dirs.owner;
    touch(&usb, &format!(".Trash-{owner}/files/a"));
    touch(&fixture.home, &format!(".Trash-{owner}/files/a"));
    touch(&fixture.base, &format!("nfs/.Trash-{owner}/files/a"));
    let table = format!(
        "50 1 8:1 / {} rw - vfat /dev/sdb1 rw\n\
         51 1 8:2 / {} rw - ext4 /dev/sda2 rw\n\
         52 1 0:9 / {} rw - nfs4 server:/x rw\n",
        usb.display(),
        fixture.home.display(),
        fixture.base.join("nfs").display(),
    );
    touch(&fixture.dirs.proc, "self/mountinfo");
    fs::write(fixture.dirs.proc.join("self/mountinfo"), table).unwrap();
    let found = scan(&fixture.dirs);
    let trash: Vec<&Entry> = found
        .found
        .iter()
        .filter(|entry| entry.kind == ItemKind::Trash)
        .collect();
    assert_eq!(trash.len(), 1, "{trash:?}");
    let entry = trash[0];
    assert_eq!(entry.path, usb.join(format!(".Trash-{owner}")));
    assert_eq!(entry.root, usb);
    assert_eq!(entry.name, usb.to_string_lossy());
    assert_eq!(entry.scope, Scope::Trash);
    assert!(!entry.ticked);
}
