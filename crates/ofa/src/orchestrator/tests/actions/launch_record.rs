//! The profile an agent started with is remembered only once it started,
//! and only for this machine's own panes.
use super::*;
use crate::{claude_session::launches, orchestrator::actions::remember_profile};

fn socket(name: &str) -> std::path::PathBuf {
    format!("/run/launch-record-test/{name}.sock").into()
}

#[test]
fn a_started_local_agent_is_remembered_with_its_terminal() {
    let socket = socket("started");
    launches::observe_boot(socket.clone(), "boot");
    let dir = Path::new("/profiles/work");
    let started = remember_profile(
        Ok(()),
        true,
        Some(socket.clone()),
        "w1:p1",
        Some("term_a"),
        Some(dir),
    );
    assert!(started.is_ok());
    assert_eq!(
        launches::config_dir(&socket, "w1:p1", "term_a", "boot"),
        Some(dir.to_owned())
    );
    // The pane id reused by another terminal is not this launch.
    assert_eq!(
        launches::config_dir(&socket, "w1:p1", "term_b", "boot"),
        None
    );
}

#[test]
fn a_failed_start_or_a_remote_pane_is_not_remembered() {
    let socket = socket("failed");
    launches::observe_boot(socket.clone(), "boot");
    let dir = Path::new("/profiles/work");
    let failed: Result<()> = Err(Error::RunNotFound("r".into()));
    assert!(
        remember_profile(
            failed,
            true,
            Some(socket.clone()),
            "w1:p1",
            Some("t"),
            Some(dir)
        )
        .is_err()
    );
    assert_eq!(launches::config_dir(&socket, "w1:p1", "t", "boot"), None);

    let remote = socket.with_file_name("remote.sock");
    launches::observe_boot(remote.clone(), "boot");
    remember_profile(
        Ok(()),
        false,
        Some(remote.clone()),
        "w1:p1",
        Some("t"),
        Some(dir),
    )
    .unwrap();
    assert_eq!(launches::config_dir(&remote, "w1:p1", "t", "boot"), None);
}
