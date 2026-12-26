//! `[cleanup]`'s automatic clean up keys: defaults, bounds, and the
//! command line that may turn one off but never on.
use super::*;
use crate::cleanup::auto;

fn files(local_text: &str) -> anyhow::Result<(TempDirectory, PathBuf, PathBuf)> {
    let temp = TempDirectory::new()?;
    let local = temp.0.join("config-gpui.local.toml");
    let daemon = temp.0.join("absent.toml");
    fs::write(&local, local_text)?;
    Ok((temp, local, daemon))
}

fn cli_set(local: &Path, daemon: &Path, key: &str, value: &str) -> Result<bool> {
    Config::edit_key_by(
        Editor::CommandLine,
        local,
        daemon,
        key,
        Some(parse_value(value)),
    )
}

fn settings_only(result: Result<bool>) -> bool {
    matches!(result, Err(Error::CleanupAuto(auto::Error::SettingsOnly)))
}

#[test]
fn automatic_clean_up_is_off_unless_the_file_says_otherwise() -> anyhow::Result<()> {
    let cleanup = Config::parse("")?.cleanup;
    assert!(!cleanup.auto_after_scan);
    assert_eq!(cleanup.auto_delay_secs, 60);
    assert_eq!(cleanup.auto_every_hours, 0);
    assert_eq!(cleanup.auto_max_gib, 50);
    assert!(!cleanup.auto_ssh);
    assert_eq!(cleanup.auto_scopes(), AutoScopes::default());
    Ok(())
}

#[test]
fn automatic_settings_out_of_bounds_refuse_the_file() {
    for (key, refused, accepted) in [
        ("auto_delay_secs", [9, 601], [10, 600]),
        ("auto_every_hours", [5, 2161], [6, 2160]),
        ("auto_max_gib", [0, 4097], [1, 4096]),
    ] {
        for value in refused {
            assert!(
                Config::parse(&format!("[cleanup]\n{key} = {value}\n")).is_err(),
                "{key} = {value}"
            );
        }
        for value in accepted {
            assert!(
                Config::parse(&format!("[cleanup]\n{key} = {value}\n")).is_ok(),
                "{key} = {value}"
            );
        }
    }
    // 0 is the schedule's off, not a bound.
    assert!(Config::parse("[cleanup]\nauto_every_hours = 0\n").is_ok());
}

#[test]
fn ssh_asks_for_nothing_while_no_automatic_clean_up_is_on() -> anyhow::Result<()> {
    let alone = Config::parse("[cleanup]\nauto_ssh = true\n")?.cleanup;
    assert_eq!(alone.auto_scopes(), AutoScopes::default());
    let with_schedule =
        Config::parse("[cleanup]\nauto_ssh = true\nauto_every_hours = 24\n")?.cleanup;
    assert_eq!(
        with_schedule.auto_scopes(),
        AutoScopes {
            after_scan: false,
            schedule: true,
            ssh: true,
        }
    );
    Ok(())
}

#[test]
fn the_command_line_never_turns_an_automatic_clean_up_on() -> anyhow::Result<()> {
    for (key, value) in [
        ("cleanup.auto_after_scan", "true"),
        ("cleanup.auto_every_hours", "24"),
        // A whole-table value counts as much as a single key.
        ("cleanup", "{ auto_every_hours = 24 }"),
        (
            "cleanup",
            "{ auto_after_scan = true, docker_idle_hours = 6 }",
        ),
    ] {
        let (_temp, local, daemon) = files("")?;
        assert!(
            settings_only(cli_set(&local, &daemon, key, value)),
            "{key} = {value}"
        );
        assert_eq!(fs::read_to_string(&local)?, "", "{key}: the file is left");
    }
    Ok(())
}

#[test]
fn the_command_line_never_widens_one_to_ssh() -> anyhow::Result<()> {
    let (_temp, local, daemon) = files("[cleanup]\nauto_every_hours = 24\n")?;
    assert!(settings_only(cli_set(
        &local,
        &daemon,
        "cleanup.auto_ssh",
        "true"
    )));
    // With nothing automatic on, the flag asks for nothing yet.
    let (_temp, local, daemon) = files("")?;
    assert!(cli_set(&local, &daemon, "cleanup.auto_ssh", "true")?);
    Ok(())
}

#[test]
fn the_command_line_may_turn_one_off_and_change_what_is_on() -> anyhow::Result<()> {
    let (_temp, local, daemon) =
        files("[cleanup]\nauto_after_scan = true\nauto_every_hours = 24\n")?;
    // An interval, delay or cap change leaves the same scopes on.
    assert!(cli_set(&local, &daemon, "cleanup.auto_every_hours", "72")?);
    assert!(cli_set(&local, &daemon, "cleanup.auto_delay_secs", "120")?);
    assert!(cli_set(&local, &daemon, "cleanup.auto_max_gib", "10")?);
    assert!(cli_set(&local, &daemon, "cleanup.auto_every_hours", "0")?);
    assert!(Config::edit_key_by(
        Editor::CommandLine,
        &local,
        &daemon,
        "cleanup.auto_after_scan",
        None
    )?);
    assert_eq!(
        Config::parse(&fs::read_to_string(&local)?)?
            .cleanup
            .auto_scopes(),
        AutoScopes::default()
    );
    Ok(())
}

#[test]
fn a_file_that_does_not_load_counts_as_nothing_on() -> anyhow::Result<()> {
    // Fixing the file with the command line may not turn anything on, and
    // the refusal says the file was the reason.
    let (_temp, local, daemon) = files("[cleanup]\nauto_every_hours = 24\nauto_max_gib = 0\n")?;
    let refused = cli_set(&local, &daemon, "cleanup.auto_max_gib", "5");
    assert!(
        matches!(
            refused,
            Err(Error::CleanupAuto(auto::Error::SettingsOnlyUnloadable))
        ),
        "{refused:?}"
    );
    assert!(
        refused
            .err()
            .is_some_and(|error| error.to_string().contains("does not load"))
    );
    Ok(())
}

#[test]
fn the_app_turns_one_on_through_its_own_confirm() -> anyhow::Result<()> {
    let (_temp, local, daemon) = files("")?;
    assert!(Config::edit_key_at(
        &local,
        &daemon,
        "cleanup.auto_every_hours",
        Some(parse_value("24"))
    )?);
    assert_eq!(
        Config::parse(&fs::read_to_string(&local)?)?
            .cleanup
            .auto_every_hours,
        24
    );
    Ok(())
}
