//! Which `rm` the removal trusts and what its end means: only GNU rm,
//! which keeps `--one-file-system`; the folder `rm` runs in checked once
//! pinned; and a signal during `rm` reported as partly removed.
use super::docker_fake::Sandbox;
use super::remove_fake::{Options, cache, dev_line, run};
use super::*;
use herdr_client::shell_quote;
use std::{fs, path::Path};

fn yarn(sandbox: &Sandbox) -> std::path::PathBuf {
    let path = sandbox.home.join(".cache/yarn");
    cache(&path);
    path
}

fn quoted(path: &Path) -> String {
    shell_quote(&path.to_string_lossy())
}

/// This machine's GNU rm, for the shims to hand the real work to.
fn gnu_rm() -> &'static str {
    ["/usr/bin/gnurm", "/bin/rm", "/usr/bin/rm"]
        .into_iter()
        .find(|candidate| {
            std::process::Command::new(candidate)
                .arg("--version")
                .output()
                .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains("GNU coreutils"))
        })
        .unwrap()
}

/// The tools with `candidates` as the places rm may be. The production
/// list is GNU's usual places, then Ubuntu's `gnurm`.
fn with_candidates(candidates: &str) -> Options<'static> {
    let list = "rm_candidates='/usr/bin/rm /bin/rm /usr/bin/gnurm'";
    assert!(removal_mod::script::TOOLS.contains(list));
    Options {
        tools: Some(
            removal_mod::script::TOOLS
                .replace(list, &format!("rm_candidates={}", shell_quote(candidates))),
        ),
        ..Options::default()
    }
}

/// uutils rm takes `--one-file-system` and ignores it, so it is never
/// trusted; GNU rm is, first in the list, or kept as `gnurm`.
#[test]
fn only_gnu_rm_is_trusted() {
    let sandbox = Sandbox::new();
    let log = sandbox.root.join("rm.log");
    tool(
        &sandbox.root,
        "uutils-rm",
        &format!(
            "case \"$1\" in --version) echo 'rm (uutils coreutils) 0.1.0' ;; *) echo uutils >> {}; exit 0 ;; esac",
            quoted(&log)
        ),
    );
    for name in ["gnu-rm", "gnurm"] {
        tool(
            &sandbox.root,
            name,
            &format!(
                "case \"$1\" in --version) echo 'rm (GNU coreutils) 9.4' ;; *) echo {name} >> {}; exec {} \"$@\" ;; esac",
                quoted(&log),
                gnu_rm()
            ),
        );
    }
    let at = |name: &str| sandbox.root.join(name).to_string_lossy().into_owned();
    let missing = at("missing-gnurm");
    for (candidates, used) in [
        (format!("{} {missing}", at("uutils-rm")), None),
        (
            format!("{} {}", at("uutils-rm"), at("gnurm")),
            Some("gnurm"),
        ),
        (format!("{} {}", at("gnu-rm"), at("gnurm")), Some("gnu-rm")),
    ] {
        let _ = fs::remove_file(&log);
        let path = yarn(&sandbox);
        let answer = run(
            &sandbox,
            &dev_line(0, "yarn", &path),
            &with_candidates(&candidates),
        );
        let logged = fs::read_to_string(&log).unwrap_or_default();
        assert!(!logged.contains("uutils"), "{candidates}: {logged}");
        match used {
            None => {
                assert_eq!(answer.warning.as_deref(), Some("tools"), "{candidates}");
                assert!(path.join("sub/blob").exists());
            }
            Some(name) => {
                assert_eq!(answer.words(), ["done"], "{candidates}");
                assert!(
                    logged.lines().all(|line| line == name),
                    "{candidates}: {logged}"
                );
                assert!(!path.exists());
            }
        }
    }
}

/// The folder `rm` runs in is checked once `cd -P` pinned it, on `.`: a
/// `stat` that tells `.` apart from the path proves which it asked.
#[test]
fn the_folder_rm_runs_in_is_checked_once_pinned() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    let stat = ["/usr/bin/stat", "/bin/stat"]
        .into_iter()
        .find(|candidate| Path::new(candidate).exists())
        .unwrap();
    tool(
        &sandbox.root,
        "dot-stat",
        &format!(
            "case \"$*\" in *'%u %g %a -- .') echo \"$(id -u) $(id -g) 777\" ;; *'%u %g %a'*) echo \"$(id -u) $(id -g) 755\" ;; *) exec {stat} \"$@\" ;; esac"
        ),
    );
    let options = Options {
        tools: Some(
            removal_mod::script::TOOLS.to_owned()
                + &format!("stat_cmd={}\n", quoted(&sandbox.root.join("dot-stat"))),
        ),
        ..Options::default()
    };
    let answer = run(&sandbox, &dev_line(0, "yarn", &path), &options);
    assert_eq!(answer.words(), ["writable"]);
    assert!(answer.cuts.is_empty());
    assert!(path.join("sub/blob").exists());
}

/// A check that fails before `rm` is `failed`; a signal that ends the step
/// while `rm` runs is `partly`, and the next item still runs.
#[test]
fn a_signal_during_rm_is_partly_removed() {
    let sandbox = Sandbox::new();
    let path = yarn(&sandbox);
    let npm = sandbox.home.join(".npm/_cacache");
    cache(&npm);
    // Kills the step running it, and the step's heartbeat, as a signal
    // from outside would; then npm's rm runs normally. The sandbox's `ps`
    // is a fake, so the shim names the system's.
    let ps = ["/usr/bin/ps", "/bin/ps"]
        .into_iter()
        .find(|candidate| Path::new(candidate).exists())
        .unwrap();
    tool(
        &sandbox.root,
        "killing-rm",
        &format!(
            "case \"$*\" in *ofa-probe*) exit 0 ;; *yarn*) kill -KILL $({ps} -o pid= --ppid \"$PPID\") \"$PPID\" ;; esac; exec {} \"$@\"",
            gnu_rm()
        ),
    );
    let options = Options {
        tools: Some(
            removal_mod::script::TOOLS.to_owned()
                + &format!("rm_cmd={}\n", quoted(&sandbox.root.join("killing-rm"))),
        ),
        ..Options::default()
    };
    let input = dev_line(0, "yarn", &path) + &dev_line(1, "npm", &npm);
    let answer = run(&sandbox, &input, &options);
    assert_eq!(answer.words(), ["partly", "done"]);
    assert_eq!(answer.cuts, ["0", "1"]);
    // A stat that fails on the folder's dev and inode, before rm.
    let path = yarn(&sandbox);
    let stat = ["/usr/bin/stat", "/bin/stat"]
        .into_iter()
        .find(|candidate| Path::new(candidate).exists())
        .unwrap();
    tool(
        &sandbox.root,
        "failing-stat",
        &format!("case \"$*\" in *'%d %i'*) exit 1 ;; *) exec {stat} \"$@\" ;; esac"),
    );
    let options = Options {
        tools: Some(
            removal_mod::script::TOOLS.to_owned()
                + &format!("stat_cmd={}\n", quoted(&sandbox.root.join("failing-stat"))),
        ),
        ..Options::default()
    };
    let answer = run(&sandbox, &dev_line(0, "yarn", &path), &options);
    assert_eq!(answer.words(), ["failed"]);
    assert!(path.join("sub/blob").exists());
}
