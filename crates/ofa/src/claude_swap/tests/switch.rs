use super::*;

fn home_with(profiles: &[&str]) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let dir = profiles_dir(home.path());
    fs::create_dir_all(&dir).unwrap();
    for name in profiles {
        fs::write(dir.join(format!("{name}.json")), "{}").unwrap();
    }
    home
}

#[test]
fn switching_without_claude_swap_or_to_a_missing_profile_changes_nothing() {
    let home = home_with(&["work"]);
    assert!(matches!(
        switch(home.path(), "work", None),
        Err(Error::NotInstalled)
    ));
    assert!(matches!(
        switch(home.path(), "gone", Some(Path::new("/nonexistent/swap.js"))),
        Err(Error::NoProfile { .. })
    ));
}

#[test]
fn a_name_that_could_be_an_option_or_a_path_is_refused_before_any_command_runs() {
    let home = home_with(&["work"]);
    for name in ["--help", "../work", "a b", ""] {
        assert!(
            matches!(
                switch(home.path(), name, Some(Path::new("/nonexistent/swap.js"))),
                Err(Error::BadName { .. })
            ),
            "{name:?} must be refused"
        );
    }
}

#[test]
fn current_is_the_pointer_when_that_profile_still_exists() {
    let home = home_with(&["work", "home"]);
    let pointer = profiles_dir(home.path()).join(".current");
    assert_eq!(current(home.path()), None);
    fs::write(&pointer, "work\n").unwrap();
    assert_eq!(current(home.path()), Some("work".to_owned()));
    fs::write(&pointer, "deleted-profile").unwrap();
    assert_eq!(current(home.path()), None);
}
