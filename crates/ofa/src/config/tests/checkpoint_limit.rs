use super::*;
use crate::config::preferences::Preference;

/// `checkpoint_limit` defaults to the built-in count, takes 1 to 500, and
/// Settings writes and removes it at the top level, keeping the rest.
#[test]
fn checkpoint_limit_reads_saves_and_resets() -> anyhow::Result<()> {
    assert_eq!(Config::parse("")?.checkpoint_limit, crate::checkpoint::KEEP);
    assert_eq!(Config::parse("checkpoint_limit = 1")?.checkpoint_limit, 1);
    assert_eq!(
        Config::parse("checkpoint_limit = 500")?.checkpoint_limit,
        500
    );
    for bad in ["checkpoint_limit = 0", "checkpoint_limit = 501"] {
        assert!(matches!(
            Config::parse(bad),
            Err(Error::InvalidCheckpointLimit)
        ));
    }

    let temp = TempDirectory::new()?;
    let path = temp.0.join("config.toml");
    fs::write(&path, "theme = 'Nord' # keep\n")?;
    Config::save_preference_path(Preference::CheckpointLimit(Some(120)), &path)?;
    let text = fs::read_to_string(&path)?;
    assert!(text.contains("# keep"));
    assert_eq!(Config::parse(&text)?.checkpoint_limit, 120);
    assert!(Config::save_preference_path(Preference::CheckpointLimit(Some(0)), &path).is_err());
    assert_eq!(
        Config::parse(&fs::read_to_string(&path)?)?.checkpoint_limit,
        120
    );

    Config::save_preference_path(Preference::CheckpointLimit(None), &path)?;
    let text = fs::read_to_string(&path)?;
    assert!(!text.contains("checkpoint_limit"));
    assert_eq!(
        Config::parse(&text)?.checkpoint_limit,
        crate::checkpoint::KEEP
    );
    Ok(())
}
