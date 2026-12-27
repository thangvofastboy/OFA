//! `[cleanup]`'s junk process clean up keys: defaults, bounds, the scopes
//! they ask for, and the command line that may turn one off but never on.
use super::*;
use crate::{
    cleanup::auto,
    config::{JunkChange, JunkScopes},
};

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

fn cli_unset(local: &Path, daemon: &Path, key: &str) -> Result<bool> {
    Config::edit_key_by(Editor::CommandLine, local, daemon, key, None)
}

fn junk_settings_only(result: &Result<bool>) -> bool {
    matches!(
        result,
        Err(Error::CleanupAuto(auto::Error::JunkSettingsOnly))
    )
}

fn junk_scopes(text: &str) -> anyhow::Result<JunkScopes> {
    Ok(Config::parse(text)?.cleanup.junk_scopes())
}

#[test]
fn junk_clean_up_is_off_unless_the_file_says_otherwise() -> anyhow::Result<()> {
    let cleanup = Config::parse("")?.cleanup;
    assert!(!cleanup.junk_docker);
    assert_eq!(cleanup.junk_every_minutes, 0);
    assert_eq!(cleanup.junk_term_secs, 10);
    assert_eq!(cleanup.junk_scopes(), JunkScopes::default());
    Ok(())
}

#[test]
fn junk_settings_out_of_bounds_refuse_the_file() {
    for (key, refused, accepted) in [
        ("junk_every_minutes", [14, 10081], [15, 10080]),
        ("junk_term_secs", [1, 61], [2, 60]),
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
    // 0 is the schedule's off, not a bound; it is no wait for the SIGTERM.
    assert!(Config::parse("[cleanup]\njunk_every_minutes = 0\n").is_ok());
    assert!(Config::parse("[cleanup]\njunk_term_secs = 0\n").is_err());
}

#[test]
fn docker_asks_for_nothing_while_the_junk_schedule_is_off() -> anyhow::Result<()> {
    assert_eq!(
        junk_scopes("[cleanup]\njunk_docker = true\n")?,
        JunkScopes::default()
    );
    assert_eq!(
        junk_scopes("[cleanup]\njunk_every_minutes = 15\n")?,
        JunkScopes {
            docker: false,
            schedule: true,
        }
    );
    assert_eq!(
        junk_scopes("[cleanup]\njunk_docker = true\njunk_every_minutes = 60\n")?,
        JunkScopes {
            docker: true,
            schedule: true,
        }
    );
    // The file clean up's schedule does not turn Docker stopping on.
    assert_eq!(
        junk_scopes("[cleanup]\njunk_docker = true\nauto_every_hours = 24\n")?,
        JunkScopes::default()
    );
    Ok(())
}

#[test]
fn junk_scopes_compare_whole() {
    let off = JunkScopes::default();
    let schedule = JunkScopes {
        docker: false,
        schedule: true,
    };
    let both = JunkScopes {
        docker: true,
        schedule: true,
    };
    assert!(!off.any());
    assert!(schedule.turns_on_from(off));
    assert!(both.turns_on_from(schedule));
    assert!(!schedule.turns_on_from(both));
    assert!(!both.turns_on_from(both));
    assert_eq!(
        both.newly_on(schedule),
        JunkScopes {
            docker: true,
            schedule: false,
        }
    );
}

#[test]
fn the_command_line_never_turns_junk_clean_up_on() -> anyhow::Result<()> {
    for (key, value) in [
        ("cleanup.junk_every_minutes", "15"),
        // A whole-table value counts as much as a single key.
        ("cleanup", "{ junk_every_minutes = 60 }"),
        (
            "cleanup",
            "{ junk_every_minutes = 15, docker_idle_hours = 6 }",
        ),
    ] {
        let (_temp, local, daemon) = files("")?;
        let result = cli_set(&local, &daemon, key, value);
        assert!(junk_settings_only(&result), "{key} = {value}: {result:?}");
        assert_eq!(fs::read_to_string(&local)?, "", "{key}: the file is left");
    }
    Ok(())
}

#[test]
fn the_command_line_never_widens_junk_clean_up_to_docker() -> anyhow::Result<()> {
    let (_temp, local, daemon) = files("[cleanup]\njunk_every_minutes = 15\n")?;
    let result = cli_set(&local, &daemon, "cleanup.junk_docker", "true");
    assert!(junk_settings_only(&result), "{result:?}");
    // With the schedule off, the flag asks for nothing yet.
    let (_temp, local, daemon) = files("")?;
    assert!(cli_set(&local, &daemon, "cleanup.junk_docker", "true")?);
    Ok(())
}

#[test]
fn the_command_line_may_turn_junk_clean_up_off_and_change_what_is_on() -> anyhow::Result<()> {
    let (_temp, local, daemon) = files("[cleanup]\njunk_every_minutes = 15\njunk_docker = true\n")?;
    // An interval or SIGTERM wait change leaves the same scopes on.
    assert!(cli_set(
        &local,
        &daemon,
        "cleanup.junk_every_minutes",
        "60"
    )?);
    assert!(cli_set(&local, &daemon, "cleanup.junk_term_secs", "30")?);
    assert!(cli_set(&local, &daemon, "cleanup.junk_docker", "false")?);
    assert!(cli_set(&local, &daemon, "cleanup.junk_every_minutes", "0")?);
    assert_eq!(
        Config::parse(&fs::read_to_string(&local)?)?
            .cleanup
            .junk_scopes(),
        JunkScopes::default()
    );
    let (_temp, local, daemon) = files("[cleanup]\njunk_every_minutes = 15\n")?;
    assert!(cli_unset(&local, &daemon, "cleanup.junk_every_minutes")?);
    assert_eq!(
        junk_scopes(&fs::read_to_string(&local)?)?,
        JunkScopes::default()
    );
    Ok(())
}

#[test]
fn a_file_that_does_not_load_counts_as_no_junk_clean_up_on() -> anyhow::Result<()> {
    // Fixing the file with the command line may not turn junk clean up on,
    // and the refusal says the file was the reason.
    let (_temp, local, daemon) = files("[cleanup]\njunk_every_minutes = 15\njunk_term_secs = 0\n")?;
    let refused = cli_set(&local, &daemon, "cleanup.junk_term_secs", "5");
    assert!(
        matches!(
            refused,
            Err(Error::CleanupAuto(auto::Error::JunkSettingsOnlyUnloadable))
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
fn one_edit_turning_both_kinds_on_is_refused_as_the_file_clean_up() -> anyhow::Result<()> {
    let (_temp, local, daemon) = files("")?;
    let refused = cli_set(
        &local,
        &daemon,
        "cleanup",
        "{ auto_every_hours = 24, junk_every_minutes = 15 }",
    );
    assert!(
        matches!(refused, Err(Error::CleanupAuto(auto::Error::SettingsOnly))),
        "{refused:?}"
    );
    assert_eq!(fs::read_to_string(&local)?, "");
    Ok(())
}

#[test]
fn the_app_turns_junk_clean_up_on_through_its_own_confirm() -> anyhow::Result<()> {
    let (_temp, local, daemon) = files("")?;
    let change = JunkChange::EveryMinutes(15);
    let value = change.value().ok_or_else(|| anyhow::anyhow!("a value"))?;
    assert!(Config::edit_key_at(
        &local,
        &daemon,
        change.key(),
        Some(value)
    )?);
    let docker = JunkChange::Docker(true);
    let value = docker.value().ok_or_else(|| anyhow::anyhow!("a value"))?;
    assert!(Config::edit_key_at(
        &local,
        &daemon,
        docker.key(),
        Some(value)
    )?);
    assert_eq!(
        junk_scopes(&fs::read_to_string(&local)?)?,
        JunkScopes {
            docker: true,
            schedule: true,
        }
    );
    Ok(())
}

#[test]
fn a_junk_change_writes_its_key_and_off_removes_it() -> anyhow::Result<()> {
    assert_eq!(JunkChange::Docker(true).key(), "cleanup.junk_docker");
    assert_eq!(
        JunkChange::EveryMinutes(60).key(),
        "cleanup.junk_every_minutes"
    );
    assert!(JunkChange::Docker(false).value().is_none());
    assert!(JunkChange::EveryMinutes(0).value().is_none());
    assert_eq!(
        JunkChange::EveryMinutes(60)
            .value()
            .and_then(|value| value.as_integer()),
        Some(60)
    );
    let mut cleanup = Config::parse("")?.cleanup;
    JunkChange::EveryMinutes(360).apply(&mut cleanup);
    JunkChange::Docker(true).apply(&mut cleanup);
    assert_eq!(cleanup.junk_every_minutes, 360);
    assert!(cleanup.junk_docker);
    Ok(())
}
