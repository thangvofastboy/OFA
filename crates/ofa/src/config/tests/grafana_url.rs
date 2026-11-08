use super::*;
use crate::config::preferences::Preference;
use std::fs;

/// The URL is saved only when it passes the same checks the config load makes,
/// and clearing it removes the key, which turns the tab off.
#[test]
fn the_grafana_url_is_saved_checked_and_cleared() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("local.toml");
    fs::write(&path, "")?;
    assert!(
        Config::save_preference_path(
            Preference::GrafanaUrl(Some("http://grafana.example.com".into())),
            &path
        )
        .is_err(),
        "plain http off localhost is refused"
    );
    Config::save_preference_path(
        Preference::GrafanaUrl(Some("https://grafana.example.com".into())),
        &path,
    )?;
    let config = Config::parse(&fs::read_to_string(&path)?)?;
    assert_eq!(config.grafana.url, "https://grafana.example.com");
    Config::save_preference_path(Preference::GrafanaUrl(None), &path)?;
    let config = Config::parse(&fs::read_to_string(&path)?)?;
    assert_eq!(config.grafana.url, "");
    Ok(())
}
