//! Git never inherits a variable that points it at another repository, so
//! `-C` alone says which repository answers.
use super::*;
use std::ffi::OsStr;

#[test]
fn git_runs_without_the_variables_that_pick_another_repository() {
    let command = git_command(["status"]);
    let envs: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
    for name in [
        "GIT_COMMON_DIR",
        "GIT_DIR",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_WORK_TREE",
    ] {
        assert!(envs.contains(&(OsStr::new(name), None)), "{name}");
    }
    assert!(envs.contains(&(OsStr::new("LC_ALL"), Some(OsStr::new("C")))));
    assert!(envs.contains(&(OsStr::new("GIT_OPTIONAL_LOCKS"), Some(OsStr::new("0")))));
}
