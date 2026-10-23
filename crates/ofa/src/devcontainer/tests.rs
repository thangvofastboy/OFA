#![allow(clippy::unwrap_used)]

use super::*;

fn sandbox() -> Sandbox {
    Sandbox {
        image: "rust:1".to_owned(),
        memory_mb: Some(4096),
        cpus: Some(2.0),
    }
}

#[test]
fn run_args_mount_the_checkout_and_end_with_the_command() {
    let args = sandbox().run_args("/home/u/wt-1", "cargo test").unwrap();
    assert_eq!(args[0], "run");
    assert!(args.contains(&"--rm".to_owned()));
    assert!(args.contains(&"type=bind,source=/home/u/wt-1,target=/workspace".to_owned()));
    assert!(args.windows(2).any(|pair| pair == ["-e", "CI=1"]));
    assert!(args.contains(&"--memory=4096m".to_owned()));
    assert!(args.contains(&"--cpus=2.00".to_owned()));
    // The image comes right before the shell that runs the command.
    let tail = &args[args.len() - 4..];
    assert_eq!(tail, ["rust:1", "sh", "-c", "cargo test"]);
}

#[test]
fn a_path_that_would_read_as_mount_options_is_refused() {
    assert!(sandbox().run_args("/tmp/a,target=/etc", "true").is_none());
    assert!(sandbox().run_args("/tmp/a\"b", "true").is_none());
}

#[test]
fn caps_are_optional() {
    let bare = Sandbox {
        image: "alpine".to_owned(),
        memory_mb: None,
        cpus: None,
    };
    let args = bare.run_args("/w", "true").unwrap();
    assert!(
        !args
            .iter()
            .any(|arg| arg.starts_with("--memory") || arg.starts_with("--cpus"))
    );
}

/// The active sandbox is process-wide, so one test sets and clears it.
#[test]
fn the_active_sandbox_is_the_one_set() {
    set(Some(sandbox()));
    assert_eq!(current(), Some(sandbox()));
    set(None);
    assert_eq!(current(), None);
}
