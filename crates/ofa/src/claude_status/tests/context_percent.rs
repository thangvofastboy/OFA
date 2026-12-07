use super::*;

fn status(model: Option<&str>, context: Option<u64>) -> Status {
    Status {
        model: model.map(str::to_owned),
        context,
        ..Status::default()
    }
}

#[test]
fn context_reads_as_a_share_of_the_models_window() {
    assert_eq!(
        status(Some("claude-opus-5-5"), Some(90_000)).context_percent(),
        Some(9.)
    );
    assert_eq!(
        status(Some("claude-haiku-4-5"), Some(170_000)).context_percent(),
        Some(85.)
    );
}

#[test]
fn an_unknown_window_or_missing_reading_gives_no_percent() {
    assert_eq!(
        status(Some("claude-opus-4-5"), Some(90_000)).context_percent(),
        None
    );
    assert_eq!(status(None, Some(90_000)).context_percent(), None);
    assert_eq!(
        status(Some("claude-opus-5-5"), None).context_percent(),
        None
    );
}

#[test]
fn the_profile_is_the_claude_swap_pointer_when_its_file_exists() {
    let home = tempfile::tempdir().unwrap();
    assert_eq!(read(home.path()).profile(), None);
    let dir = crate::claude_swap::profiles_dir(home.path());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".current"), "work\n").unwrap();
    std::fs::write(dir.join("work.json"), "{}").unwrap();
    assert_eq!(read(home.path()).profile(), Some("work"));
}
