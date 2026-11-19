use super::*;

/// The daemon outlives an AppImage launch, so it must not inherit the launch's
/// variables; a login shell started by the app would otherwise pass them on.
#[test]
fn a_started_daemon_drops_the_appimage_launch_variables() {
    let mut command = Command::new("herdr");
    for key in LAUNCHER_ENV {
        command.env(key, "/tmp/.mount_ofa");
    }
    command.env("PATH", "/usr/bin");
    drop_launcher_env(&mut command);
    for key in LAUNCHER_ENV {
        assert_eq!(
            command
                .get_envs()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value),
            Some(None),
            "{key} must be removed"
        );
    }
    assert!(
        command
            .get_envs()
            .any(|(name, value)| name == "PATH" && value.is_some())
    );
}
