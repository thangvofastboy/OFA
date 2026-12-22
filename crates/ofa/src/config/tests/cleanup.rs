use super::*;

#[test]
fn cleanup_defaults_apply_when_the_section_is_absent() -> anyhow::Result<()> {
    let cleanup = Config::parse("")?.cleanup;
    assert_eq!(cleanup, Cleanup::default());
    assert_eq!(cleanup.docker_idle_hours, 24);
    assert!(cleanup.docker_keep.is_empty());
    assert_eq!(cleanup.docker_max_uptime_days, 14);
    Ok(())
}

#[test]
fn cleanup_section_parses() -> anyhow::Result<()> {
    let cleanup = Config::parse(
        "[cleanup]\ndocker_idle_hours = 6\ndocker_keep = ['portainer', 'proj-db-1']\ndocker_max_uptime_days = 30\n",
    )?
    .cleanup;
    assert_eq!(cleanup.docker_idle_hours, 6);
    assert_eq!(cleanup.docker_keep, ["portainer", "proj-db-1"]);
    assert_eq!(cleanup.docker_max_uptime_days, 30);
    Ok(())
}

#[test]
fn cleanup_thresholds_below_one_are_refused() {
    for key in ["docker_idle_hours", "docker_max_uptime_days"] {
        assert!(
            Config::parse(&format!("[cleanup]\n{key} = 0\n")).is_err(),
            "{key}"
        );
        assert!(Config::parse(&format!("[cleanup]\n{key} = 1\n")).is_ok());
    }
}

#[test]
fn cleanup_bad_keep_names_and_unknown_keys_are_refused() {
    for text in [
        "[cleanup]\ndocker_keep = ['-rm']\n",
        "[cleanup]\ndocker_keep = ['a b']\n",
        "[cleanup]\ndocker_keep = ['']\n",
        "[cleanup]\ndocker_stop = true\n",
    ] {
        assert!(Config::parse(text).is_err(), "{text}");
    }
}
