use super::*;
use usage::from_state;

fn profile(name: &str, five: Option<f64>, seven: Option<f64>, disabled: bool) -> Profile {
    Profile {
        disabled,
        email: None,
        five_hour: five,
        limits: Vec::new(),
        name: name.into(),
        note: None,
        seven_day: seven,
        updated: None,
    }
}

#[test]
fn usage_comes_from_the_cache_entry_keyed_by_the_profile() {
    let cache = json!({
        "work|a@x.com": {"limits": [["5 giờ", 42.5, "d"], ["7 ngày", 10, "d"]]},
        "workshop|b@x.com": {"limits": [["5 giờ", 99, "d"]]},
    });
    let disabled = json!(["spare"]);
    let work = from_state("work".into(), Some(&disabled), Some(&cache));
    assert_eq!(
        (
            work.five_hour,
            work.seven_day,
            work.disabled,
            work.email.as_deref()
        ),
        (Some(42.5), Some(10.), false, Some("a@x.com"))
    );
    let spare = from_state("spare".into(), Some(&disabled), Some(&cache));
    assert!(spare.disabled && spare.five_hour.is_none());
    let none = from_state("work".into(), None, None);
    assert_eq!((none.five_hour, none.disabled), (None, false));
}

#[test]
fn nonsense_percentages_are_clamped_or_ignored() {
    let cache = json!({"p|e": {"limits": [["5 giờ", 400, "d"], ["7 ngày", "lots", "d"]]}});
    let p = from_state("p".into(), None, Some(&cache));
    assert_eq!((p.five_hour, p.seven_day), (Some(100.), None));
}

#[test]
fn the_least_used_enabled_profile_wins_and_unknown_ranks_last() {
    let all = [
        profile("a", Some(60.), Some(1.), false),
        profile("b", Some(20.), Some(50.), false),
        profile("c", Some(5.), Some(1.), true),
        profile("d", None, None, false),
    ];
    assert_eq!(least_used(&all, &[]).unwrap().name, "b");
    assert_eq!(least_used(&all, &["b".into()]).unwrap().name, "a");
    assert_eq!(
        least_used(&all, &["a".into(), "b".into()]).unwrap().name,
        "d"
    );
    assert!(least_used(&all[2..3], &[]).is_none());
    // Equal use: the 7-day window, then the name, decide.
    let tied = [
        profile("y", Some(10.), Some(30.), false),
        profile("x", Some(10.), Some(30.), false),
        profile("z", Some(10.), Some(5.), false),
    ];
    assert_eq!(least_used(&tied, &[]).unwrap().name, "z");
    assert_eq!(least_used(&tied[..2], &[]).unwrap().name, "x");
}

#[test]
fn profiles_are_listed_from_files_without_reading_their_credentials() {
    let home = tempfile::tempdir().unwrap();
    let dir = profiles_dir(home.path());
    fs::create_dir_all(&dir).unwrap();
    // A profile file is never opened, so even unreadable JSON is fine here.
    fs::write(dir.join("work.json"), "not json: secret").unwrap();
    fs::write(dir.join("personal.json"), "{}").unwrap();
    fs::write(dir.join(".current"), "work").unwrap();
    fs::write(dir.join(".disabled.json"), r#"["personal"]"#).unwrap();
    fs::write(dir.join("bad name.json"), "{}").unwrap();
    let found = profiles(home.path());
    let names: Vec<_> = found
        .iter()
        .map(|p| (p.name.as_str(), p.disabled))
        .collect();
    assert_eq!(names, [("personal", true), ("work", false)]);
    assert!(profiles(&home.path().join("missing")).is_empty());
}

#[test]
fn a_session_dir_refuses_names_that_could_escape() {
    let home = Path::new("/h");
    for bad in ["", "..", "../x", "a/b", ".hidden", "-x", "a b"] {
        assert!(
            matches!(session_dir(home, bad), Err(Error::BadName { .. })),
            "{bad}"
        );
    }
    assert_eq!(
        session_dir(home, "work").unwrap(),
        Path::new("/h/.config/claude-cli-profiles/.sessions/work")
    );
}

#[test]
fn a_session_with_credentials_is_used_as_it_is_and_a_missing_profile_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let dir = profiles_dir(home.path());
    fs::create_dir_all(dir.join(".sessions/work")).unwrap();
    assert!(matches!(
        prepare(home.path(), "work", None),
        Err(Error::NoProfile { .. })
    ));
    fs::write(dir.join("work.json"), "{}").unwrap();
    assert!(matches!(
        prepare(home.path(), "work", None),
        Err(Error::NotInstalled)
    ));
    let credentials = dir.join(".sessions/work/.credentials.json");
    fs::write(&credentials, r#"{"claudeAiOauth":{"accessToken":"live"}}"#).unwrap();
    assert_eq!(
        prepare(home.path(), "work", None).unwrap(),
        SessionDir(dir.join(".sessions/work"))
    );
}

#[test]
#[cfg(not(target_os = "macos"))]
fn a_logged_out_session_is_prepared_again_from_its_profile() {
    let home = tempfile::tempdir().unwrap();
    let dir = profiles_dir(home.path());
    fs::create_dir_all(dir.join(".sessions/work")).unwrap();
    fs::write(dir.join("work.json"), "{}").unwrap();
    for blank in [
        r#"{"claudeAiOauth":{"accessToken":"","refreshToken":"","expiresAt":0}}"#,
        "{}",
        "not json",
    ] {
        fs::write(dir.join(".sessions/work/.credentials.json"), blank).unwrap();
        // Without swap.js the refill is refused rather than the blank login used.
        assert!(
            matches!(prepare(home.path(), "work", None), Err(Error::NotInstalled)),
            "{blank}"
        );
    }
}

#[test]
fn swap_js_is_found_by_environment_or_next_to_its_plugin_manifest() {
    let home = tempfile::tempdir().unwrap();
    assert_eq!(find_swap_js(home.path(), None), None);
    let plugin = home.path().join(".claude/plugins/cache/x/claude-swap/0.4");
    fs::create_dir_all(plugin.join(".claude-plugin")).unwrap();
    fs::write(plugin.join("swap.js"), "").unwrap();
    // Without the manifest it is some other swap.js.
    assert_eq!(find_swap_js(home.path(), None), None);
    fs::write(plugin.join(".claude-plugin/plugin.json"), "{}").unwrap();
    assert_eq!(
        find_swap_js(home.path(), None),
        Some(plugin.join("swap.js"))
    );
    let chosen = home.path().join("elsewhere.js");
    assert_eq!(find_swap_js(home.path(), Some(&chosen)), None);
    fs::write(&chosen, "").unwrap();
    assert_eq!(find_swap_js(home.path(), Some(&chosen)), Some(chosen));
}

#[test]
fn the_installed_swap_js_wins_over_older_cached_versions() {
    let home = tempfile::tempdir().unwrap();
    let plugins = home.path().join(".claude/plugins");
    for version in ["0.6.1", "0.8.2"] {
        let dir = plugins.join("cache/claude-swap/profile-swap").join(version);
        fs::create_dir_all(dir.join(".claude-plugin")).unwrap();
        fs::write(dir.join(".claude-plugin/plugin.json"), "{}").unwrap();
        fs::write(dir.join("swap.js"), "").unwrap();
    }
    let newest = plugins.join("cache/claude-swap/profile-swap/0.8.2");
    // Without the installed list the walk meets the oldest first.
    assert_eq!(
        find_swap_js(home.path(), None),
        Some(plugins.join("cache/claude-swap/profile-swap/0.6.1/swap.js"))
    );
    // Another plugin's swap.js, with no plugin manifest beside it, is not it.
    let other = plugins.join("cache/x/other/1.0");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("swap.js"), "").unwrap();
    let list = serde_json::json!({"version": 2, "plugins": {
        "other@x": [{"installPath": other.to_str().unwrap()}],
        "profile-swap@claude-swap": [{"installPath": newest.to_str().unwrap()}],
    }});
    fs::write(plugins.join("installed_plugins.json"), list.to_string()).unwrap();
    assert_eq!(
        find_swap_js(home.path(), None),
        Some(newest.join("swap.js"))
    );
}

#[test]
fn sort_for_display_places_current_then_lowest_usage_then_disabled() {
    let all = [
        profile("disabled", Some(1.), Some(1.), true),
        profile("busy", Some(75.), Some(30.), false),
        profile("fresh", Some(12.), Some(10.), false),
        profile("unknown", None, None, false),
        profile("active", Some(60.), Some(50.), false),
    ];
    let names: Vec<_> = sort_for_display(&all, Some("active"))
        .into_iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, ["active", "fresh", "busy", "unknown", "disabled"]);
}
