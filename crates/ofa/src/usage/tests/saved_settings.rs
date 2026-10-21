//! Provider settings saved from Settings: they round-trip, fill only what the
//! config file leaves unset, and give way to an environment variable.
use super::*;
use crate::usage::{saved::Saved, settings::ProviderSettings};
use secrecy::ExposeSecret;

fn value(settings: &ProviderSettings, name: &str) -> Option<String> {
    settings
        .get(name)
        .map(|value| value.expose_secret().to_owned())
}

#[test]
fn saved_values_fill_what_the_config_and_environment_leave_unset() {
    let openrouter = provider("openrouter");
    let mut saved = Saved::default();
    saved
        .set("openrouter", "api_key", Some(" sk-saved "))
        .unwrap();
    saved
        .set("openrouter", "management_api_key", Some("mk-saved"))
        .unwrap();
    let saved = crate::usage::saved::round_trip(&saved);

    let merged = saved.merged(openrouter, None, |_| false).unwrap();
    assert_eq!(value(&merged, "api_key").as_deref(), Some("sk-saved"));

    let config = ProviderSettings::default().with("api_key", "sk-config");
    let merged = saved.merged(openrouter, Some(&config), |_| false).unwrap();
    assert_eq!(value(&merged, "api_key").as_deref(), Some("sk-config"));
    assert_eq!(
        value(&merged, "management_api_key").as_deref(),
        Some("mk-saved")
    );

    let merged = saved
        .merged(openrouter, None, |name| name == "OPENROUTER_API_KEY")
        .unwrap();
    assert_eq!(value(&merged, "api_key"), None);

    assert!(saved.merged(provider("claude"), None, |_| false).is_none());
}

#[test]
fn only_declared_settings_are_saved_and_empty_removes() {
    let mut saved = Saved::default();
    assert!(saved.set("openrouter", "password", Some("x")).is_err());
    assert!(saved.set("nope", "api_key", Some("x")).is_err());
    saved.set("openrouter", "api_key", Some("sk")).unwrap();
    saved.set("openrouter", "api_key", Some("  ")).unwrap();
    assert!(
        saved
            .merged(provider("openrouter"), None, |_| false)
            .is_none()
    );
}
