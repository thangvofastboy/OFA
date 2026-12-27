//! Each check of the removal script, run by `/bin/sh` against a sandbox
//! home with the real `rm`: every refusal fails exactly one check, says
//! which, and leaves the folder and the canary beside it.
use super::docker_fake::Sandbox;
use super::remove_fake::{Options, cache, canary_kept, dev_line, run};
use super::*;
use herdr_client::shell_quote;
use std::{fs, os::unix::fs::symlink, path::Path, process::Command, time::Duration};

fn yarn(sandbox: &Sandbox) -> std::path::PathBuf {
    let path = sandbox.home.join(".cache/yarn");
    cache(&path);
    path
}

fn env(name: &str, value: &Path) -> String {
    format!(
        "{name}={}\nexport {name}\n",
        shell_quote(&value.to_string_lossy())
    )
}

#[test]
fn a_checked_cache_is_removed_and_nothing_beside_it() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    // A link inside the cache goes with it; what it points at stays.
    let outside = sandbox.root.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("precious"), b"keep").unwrap();
    symlink(&outside, path.join("sub/link")).unwrap();
    let answer = run(&sandbox, &dev_line(0, "yarn", &path), &Options::default());
    assert_eq!(answer.starts, ["0"]);
    assert_eq!(answer.cuts, ["0"]);
    assert_eq!(answer.ends, [("0".into(), "done".into(), "4".into())]);
    assert!(answer.free);
    assert!(!path.exists());
    assert!(canary_kept(&path));
    assert!(outside.join("precious").exists());
}

#[test]
fn a_cache_that_is_gone_is_said_so() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    let line = dev_line(0, "yarn", &path);
    fs::remove_dir_all(&path).unwrap();
    assert_eq!(run(&sandbox, &line, &Options::default()).words(), ["gone"]);
}

#[test]
fn a_cache_swapped_for_a_link_is_refused() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    let line = dev_line(0, "yarn", &path);
    let victim = sandbox.root.join("victim");
    cache(&victim);
    fs::remove_dir_all(&path).unwrap();
    symlink(&victim, &path).unwrap();
    assert_eq!(run(&sandbox, &line, &Options::default()).words(), ["link"]);
    assert!(victim.join("sub/blob").exists());
}

#[test]
fn a_folder_on_the_way_swapped_for_a_link_is_refused() {
    let sandbox = Sandbox::new();
    let real = sandbox.root.join("registry");
    cache(&real.join("cache"));
    fs::create_dir_all(sandbox.home.join(".cargo")).unwrap();
    symlink(&real, sandbox.home.join(".cargo/registry")).unwrap();
    // Sent as the scan would have resolved it, before the link appeared.
    let line = dev_line(0, "cargo registry cache", &real.join("cache"));
    assert_eq!(run(&sandbox, &line, &Options::default()).words(), ["link"]);
    assert!(real.join("cache/sub/blob").exists());
}

/// The script removes only what it derives from the device's own
/// environment: a sent path that is not that is never followed.
#[test]
fn a_path_the_environment_no_longer_gives_is_refused() {
    let sandbox = Sandbox::new();
    let old = sandbox.root.join("old-pip");
    cache(&old);
    fs::create_dir_all(old.join("http")).unwrap();
    let new = sandbox.root.join("new-pip");
    fs::create_dir_all(new.join("http")).unwrap();
    let line = dev_line(0, "pip", &old);
    let options = Options {
        env: &env("PIP_CACHE_DIR", &new),
        ..Options::default()
    };
    assert_eq!(run(&sandbox, &line, &options).words(), ["moved"]);
    assert!(old.join("sub/blob").exists() && new.exists());
    // And with GOCACHE unset now, the default go cache is not the one sent.
    let go = sandbox.root.join("go-cache");
    cache(&go);
    fs::write(go.join("README"), b"").unwrap();
    fs::write(go.join("trim.txt"), b"").unwrap();
    let line = dev_line(0, "go", &go);
    assert_eq!(
        run(&sandbox, &line, &Options::default()).words(),
        ["gone"],
        "the default go cache does not exist"
    );
    assert!(go.join("sub/blob").exists());
}

#[test]
fn another_folder_at_the_same_path_is_refused() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    let line = dev_line(0, "yarn", &path);
    // Keep the old inode alive elsewhere so the new folder cannot reuse it.
    fs::rename(&path, sandbox.root.join("held")).unwrap();
    cache(&path);
    let answer = run(&sandbox, &line, &Options::default());
    assert_eq!(answer.words(), ["replaced"]);
    assert!(answer.cuts.is_empty(), "no rm started");
    assert!(path.join("sub/blob").exists());
}

#[test]
fn the_home_folder_is_never_a_cache() {
    let sandbox = Sandbox::new();
    fs::create_dir_all(sandbox.home.join("http")).unwrap();
    fs::write(sandbox.home.join("keep"), b"keep").unwrap();
    let line = dev_line(0, "pip", &sandbox.home);
    let options = Options {
        env: &env("PIP_CACHE_DIR", &sandbox.home),
        ..Options::default()
    };
    assert_eq!(run(&sandbox, &line, &options).words(), ["home"]);
    assert!(sandbox.home.join("keep").exists());
}

#[test]
fn a_name_with_a_space_is_refused() {
    let sandbox = Sandbox::new();
    let spaced = sandbox.root.join("my cache");
    cache(&spaced.join("yarn"));
    // The request cannot carry the space: the script refuses on its own
    // derived path, before comparing it.
    let line =
        dev_line(0, "yarn", &sandbox.root.join("my cache/yarn")).replace("my cache", "my_cache");
    let options = Options {
        env: &env("XDG_CACHE_HOME", &spaced),
        ..Options::default()
    };
    assert_eq!(run(&sandbox, &line, &options).words(), ["name"]);
    assert!(spaced.join("yarn/sub/blob").exists());
}

/// A folder someone else owns: `/proc/1`, which no user can delete anyway.
#[test]
fn a_folder_someone_else_owns_is_refused() {
    let sandbox = Sandbox::new();
    let line = dev_line(0, "go", Path::new("/proc/1"));
    let options = Options {
        env: "GOCACHE=/proc/1\nexport GOCACHE\n",
        ..Options::default()
    };
    assert_eq!(run(&sandbox, &line, &options).words(), ["owner"]);
}

#[test]
fn a_cache_with_a_mount_in_it_is_refused() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    let real = fs::canonicalize(&path).unwrap();
    let table = sandbox.root.join("mountinfo");
    fs::write(
        &table,
        format!(
            "22 1 0:21 / / rw - ext4 /dev/sda1 rw\n36 22 0:30 / {}/sub rw - tmpfs tmpfs rw\n",
            real.display()
        ),
    )
    .unwrap();
    let options = Options {
        mountinfo: Some(&table),
        ..Options::default()
    };
    let line = dev_line(0, "yarn", &path);
    assert_eq!(run(&sandbox, &line, &options).words(), ["mount"]);
    assert!(path.join("sub/blob").exists());
    // An unreadable table fails rather than guesses.
    let options = Options {
        mountinfo: Some(&sandbox.root.join("missing")),
        ..Options::default()
    };
    assert_eq!(run(&sandbox, &line, &options).words(), ["failed"]);
    assert!(path.join("sub/blob").exists());
}

#[test]
fn a_cache_whose_marker_is_gone_is_refused() {
    let sandbox = Sandbox::new();
    let pip = sandbox.home.join(".cache/pip");
    cache(&pip);
    let line = dev_line(0, "pip", &pip);
    assert_eq!(
        run(&sandbox, &line, &Options::default()).words(),
        ["marker"]
    );
    assert!(pip.join("sub/blob").exists());
}

/// A real program named for the row runs: `ps` from the system sees it.
/// Composer, which no other test removes, so the program cannot reach them.
#[test]
fn a_cache_a_program_uses_now_is_refused() {
    let sandbox = Sandbox::new();
    let path = sandbox.home.join(".cache/composer");
    cache(&path);
    fs::create_dir_all(path.join("repo")).unwrap();
    let program = sandbox.root.join("composer");
    let sleep = ["/usr/bin/sleep", "/bin/sleep"]
        .into_iter()
        .find(|candidate| Path::new(candidate).exists())
        .unwrap();
    symlink(sleep, &program).unwrap();
    let mut child = Command::new(&program).arg("30").spawn().unwrap();
    let options = Options {
        real_ps: true,
        ..Options::default()
    };
    let answer = run(&sandbox, &dev_line(0, "composer", &path), &options);
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(answer.words(), ["in_use"]);
    assert!(path.join("sub/blob").exists());
}

#[test]
fn a_cache_a_pane_is_open_in_is_refused_but_not_one_under_a_pane() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    for pane in [path.join("sub"), path.clone()] {
        let input = format!("O {}\n{}", pane.display(), dev_line(0, "yarn", &path));
        assert_eq!(run(&sandbox, &input, &Options::default()).words(), ["open"]);
        assert!(path.join("sub/blob").exists());
    }
    let input = format!(
        "O {}\n{}",
        sandbox.home.display(),
        dev_line(0, "yarn", &path)
    );
    assert_eq!(run(&sandbox, &input, &Options::default()).words(), ["done"]);
}

/// A slow `rm` beyond its budget is stopped, and the next item still runs.
#[test]
fn a_hung_rm_fails_its_item_and_the_batch_goes_on() {
    let sandbox = Sandbox::new();
    let first = yarn(&sandbox);
    let pip = sandbox.home.join(".cache/pip");
    cache(&pip);
    fs::create_dir_all(pip.join("http")).unwrap();
    tool(
        &sandbox.root,
        "slow-rm",
        "case \"$*\" in *ofa-probe*) exit 0 ;; esac; exec sleep 30",
    );
    let slow = sandbox.root.join("slow-rm");
    let tools = removal_mod::script::TOOLS.replace("rm_budget=1800", "rm_budget=2")
        + &format!("rm_cmd={}\n", shell_quote(&slow.to_string_lossy()));
    let options = Options {
        tools: Some(tools),
        ..Options::default()
    };
    let input = dev_line(0, "yarn", &first) + &dev_line(1, "pip", &pip);
    let started = std::time::Instant::now();
    let answer = run(&sandbox, &input, &options);
    assert!(started.elapsed() < Duration::from_secs(20));
    // Stopped after its rm started: either may be partly removed.
    assert_eq!(answer.words(), ["partly", "partly"]);
    assert_eq!(answer.cuts, ["0", "1"]);
    assert_eq!(answer.starts, ["0", "1"]);
}

/// Programs on `PATH` named like the trusted ones are never run.
#[test]
fn programs_on_path_are_not_trusted() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    let ran = sandbox.root.join("shim-ran");
    for name in ["rm", "stat", "id", "df", "awk", "grep"] {
        tool(
            &sandbox.bin,
            name,
            &format!(
                "echo {name} >> {}; exit 0",
                shell_quote(&ran.to_string_lossy())
            ),
        );
    }
    let answer = run(&sandbox, &dev_line(0, "yarn", &path), &Options::default());
    assert_eq!(answer.words(), ["done"]);
    assert!(!path.exists());
    assert!(!ran.exists(), "{:?}", fs::read_to_string(&ran));
}

#[test]
fn it_never_runs_as_root() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    tool(&sandbox.root, "root-id", "echo 0");
    let tools = removal_mod::script::TOOLS.to_owned()
        + &format!(
            "id_cmd={}\n",
            shell_quote(&sandbox.root.join("root-id").to_string_lossy())
        );
    let options = Options {
        tools: Some(tools),
        ..Options::default()
    };
    let answer = run(&sandbox, &dev_line(0, "yarn", &path), &options);
    assert_eq!(answer.warning.as_deref(), Some("root"));
    assert!(answer.starts.is_empty() && answer.ends.is_empty());
    assert!(path.join("sub/blob").exists());
}

#[test]
fn without_its_trusted_tools_it_removes_nothing() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    let options = Options {
        tools: Some(removal_mod::script::TOOLS.replace(
            "stat_cmd=$(tool_path stat)",
            "stat_cmd=$(tool_path no-such-stat)",
        )),
        ..Options::default()
    };
    let answer = run(&sandbox, &dev_line(0, "yarn", &path), &options);
    assert_eq!(answer.warning.as_deref(), Some("tools"));
    assert!(answer.starts.is_empty());
    assert!(path.join("sub/blob").exists());
}

/// `rm` runs from the verified parent, on the folder's own name, without
/// crossing into another file system.
#[test]
fn rm_runs_from_the_parent_on_the_name_alone() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    let log = sandbox.root.join("rm.log");
    tool(
        &sandbox.root,
        "logging-rm",
        &format!(
            "{{ pwd -P; printf '%s\\n' \"$@\"; }} > {}; exec /bin/rm \"$@\"",
            shell_quote(&log.to_string_lossy())
        ),
    );
    let tools = removal_mod::script::TOOLS.to_owned()
        + &format!(
            "rm_cmd={}\n",
            shell_quote(&sandbox.root.join("logging-rm").to_string_lossy())
        );
    let options = Options {
        tools: Some(tools),
        ..Options::default()
    };
    let parent = fs::canonicalize(path.parent().unwrap()).unwrap();
    let answer = run(&sandbox, &dev_line(0, "yarn", &path), &options);
    assert_eq!(answer.words(), ["done"]);
    let logged = fs::read_to_string(&log).unwrap();
    assert_eq!(
        logged.lines().collect::<Vec<_>>(),
        [
            parent.to_str().unwrap(),
            "-rf",
            "--one-file-system",
            "--",
            "./yarn"
        ]
    );
}

/// The script reaches the device as a shell's argument, so `ps` lists its
/// text, which names every row's programs; that text, and any other run of
/// it, is not a program of a row.
#[test]
fn the_script_s_own_text_is_not_a_program_of_a_row() {
    let sandbox = Sandbox::new();
    let gradle = sandbox.home.join(".gradle/caches");
    let script_line = "/bin/sh -c self_mark=ofa-cleanup-script ... c:GradleDaemon";
    for (args, word) in [
        (script_line, "done"),
        (
            "java -cp gradle.jar org.gradle.launcher.daemon.bootstrap.GradleDaemon 8.5",
            "in_use",
        ),
    ] {
        cache(&gradle);
        tool(
            &sandbox.root,
            "listing-ps",
            &format!(
                "case \"$*\" in *comm*) echo sh ;; *) echo {} ;; esac",
                shell_quote(args)
            ),
        );
        let tools = removal_mod::script::TOOLS.to_owned()
            + &format!(
                "ps_cmd={}\n",
                shell_quote(&sandbox.root.join("listing-ps").to_string_lossy())
            );
        let options = Options {
            tools: Some(tools),
            real_ps: true,
            ..Options::default()
        };
        let answer = run(&sandbox, &dev_line(0, "gradle", &gradle), &options);
        assert_eq!(answer.words(), [word], "{args}");
    }
}

/// With this machine's own `ps`, which lists the script itself and the
/// other tests' runs of it, nothing running is a row's program.
#[test]
fn this_machine_s_ps_does_not_see_the_script_as_a_program() {
    // Unless a Gradle daemon really runs here, which the test cannot stop.
    let daemon = fs::read_dir("/proc").unwrap().flatten().any(|entry| {
        fs::read(entry.path().join("cmdline")).is_ok_and(|cmdline| {
            let text = String::from_utf8_lossy(&cmdline);
            text.contains("GradleDaemon") && !text.contains("ofa-cleanup-script")
        })
    });
    let sandbox = Sandbox::new();
    let mut rows = vec![("composer", sandbox.home.join(".cache/composer"))];
    if !daemon {
        rows.push(("gradle", sandbox.home.join(".gradle/caches")));
    }
    let options = Options {
        real_ps: true,
        ..Options::default()
    };
    for (row, path) in rows {
        cache(&path);
        fs::create_dir_all(path.join("repo")).unwrap();
        let answer = run(&sandbox, &dev_line(0, row, &path), &options);
        assert_eq!(answer.words(), ["done"], "{row}");
    }
}

/// Anyone else who can write the folder holding the cache could swap it
/// under `rm`; a sticky folder stops that. The user's own group writing
/// it is the normal umask 002 case, so that is allowed.
#[test]
fn a_cache_in_a_folder_others_can_write_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let sandbox = Sandbox::new();
    let parent = sandbox.home.join(".cache");
    for (mode, word) in [(0o775, "done"), (0o777, "writable"), (0o1777, "done")] {
        let path = yarn(&sandbox);
        fs::set_permissions(&parent, fs::Permissions::from_mode(mode)).unwrap();
        let answer = run(&sandbox, &dev_line(0, "yarn", &path), &Options::default());
        assert_eq!(answer.words(), [word], "{mode:o}");
        assert_eq!(path.exists(), word != "done", "{mode:o}");
    }
}

/// A `stat` that reports the folder holding the cache as owned by the user
/// with `group` and `mode`; the rest goes to the real one.
fn stat_parent(sandbox: &Sandbox, owner: &str, group: &str, mode: &str) -> Options<'static> {
    let stat = ["/usr/bin/stat", "/bin/stat"]
        .into_iter()
        .find(|candidate| Path::new(candidate).exists())
        .unwrap();
    tool(
        &sandbox.root,
        "parent-stat",
        &format!(
            "case \"$*\" in *'%u %g %a'*) echo \"{owner} {group} {mode}\" ;; *) exec {stat} \"$@\" ;; esac"
        ),
    );
    let tools = removal_mod::script::TOOLS.to_owned()
        + &format!(
            "stat_cmd={}\n",
            shell_quote(&sandbox.root.join("parent-stat").to_string_lossy())
        );
    Options {
        tools: Some(tools),
        ..Options::default()
    }
}

/// Another group writing the folder holding the cache is refused, unless
/// the folder is sticky.
#[test]
fn a_cache_in_a_folder_another_group_can_write_is_refused() {
    let sandbox = Sandbox::new();
    for (mode, word) in [("775", "writable"), ("1775", "done")] {
        let path = yarn(&sandbox);
        let options = stat_parent(&sandbox, "$(id -u)", "999999", mode);
        let answer = run(&sandbox, &dev_line(0, "yarn", &path), &options);
        assert_eq!(answer.words(), [word], "{mode}");
        assert_eq!(path.exists(), word != "done", "{mode}");
    }
}

/// A folder holding the cache that another user owns: a `stat` that says
/// so, as no test can make one.
#[test]
fn a_cache_in_a_folder_another_user_owns_is_refused() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    let options = stat_parent(&sandbox, "0", "0", "755");
    let answer = run(&sandbox, &dev_line(0, "yarn", &path), &options);
    assert_eq!(answer.words(), ["owner"]);
    assert!(path.join("sub/blob").exists());
}

/// An `rm` without `--one-file-system`, as BusyBox has, is found before any
/// item rather than failing every one.
#[test]
fn an_rm_that_cannot_stay_on_one_file_system_is_refused_up_front() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    tool(
        &sandbox.root,
        "busybox-rm",
        "case \"$*\" in *--one-file-system*) exit 1 ;; esac; exec /bin/rm \"$@\"",
    );
    let tools = removal_mod::script::TOOLS.to_owned()
        + &format!(
            "rm_cmd={}\n",
            shell_quote(&sandbox.root.join("busybox-rm").to_string_lossy())
        );
    let options = Options {
        tools: Some(tools),
        ..Options::default()
    };
    let answer = run(&sandbox, &dev_line(0, "yarn", &path), &options);
    assert_eq!(answer.warning.as_deref(), Some("tools"));
    assert!(answer.starts.is_empty());
    assert!(path.join("sub/blob").exists());
}
