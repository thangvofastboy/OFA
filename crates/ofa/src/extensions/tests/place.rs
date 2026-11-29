//! Where a tool's command runs: the pane's folder and its session's config.
use super::*;
use std::{ffi::OsStr, path::Path, process::Command};

fn config_dir(command: &Command) -> Option<Option<&OsStr>> {
    command
        .get_envs()
        .find(|(key, _)| *key == "CLAUDE_CONFIG_DIR")
        .map(|(_, value)| value)
}

#[test]
fn a_command_runs_in_the_given_folder_with_the_given_config() {
    let mut command = Command::new("claude");
    let dir = Path::new("/profiles/.sessions/work");
    cli::place(
        &mut command,
        Place {
            config: ConfigEnv::Dir(dir),
            cwd: Some(Path::new("/work/app")),
        },
    );
    assert_eq!(command.get_current_dir(), Some(Path::new("/work/app")));
    assert_eq!(config_dir(&command), Some(Some(dir.as_os_str())));
}

#[test]
fn the_default_config_removes_an_inherited_variable() {
    let mut command = Command::new("claude");
    command.env("CLAUDE_CONFIG_DIR", "/from/login/shell");
    cli::place(
        &mut command,
        Place {
            config: ConfigEnv::Default,
            cwd: None,
        },
    );
    assert_eq!(command.get_current_dir(), None);
    assert_eq!(config_dir(&command), Some(None));
}

#[test]
fn inheriting_leaves_the_command_as_it_was() {
    let mut command = Command::new("claude");
    cli::place(&mut command, Place::default());
    assert_eq!(command.get_current_dir(), None);
    assert_eq!(config_dir(&command), None);
}
