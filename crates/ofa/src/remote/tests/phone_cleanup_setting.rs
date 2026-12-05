//! `phone_cleanup` in `ofa-remote.toml`: read from either key, written so an
//! older OFA still reads every mode but the new one, keeping the user's
//! comments.
use crate::remote::config::{Parse, PhoneCleanup, Settings};

fn mode(text: &str) -> PhoneCleanup {
    Settings::parse(text).unwrap().phone_cleanup
}

/// Saves `mode` over a file holding `start`; returns the file, after checking
/// it reads back as what was saved.
fn saved(start: &str, mode: PhoneCleanup) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ofa-remote.toml");
    std::fs::write(&path, start).unwrap();
    let mut settings = Settings::load(&path).unwrap();
    settings.phone_cleanup = mode;
    settings.save(&path).unwrap();
    assert_eq!(Settings::load(&path).unwrap(), settings, "{mode:?}");
    std::fs::read_to_string(&path).unwrap()
}

#[test]
fn it_is_off_unless_a_key_turns_it_on() {
    assert_eq!(Settings::default().phone_cleanup, PhoneCleanup::Off);
    assert_eq!(mode(""), PhoneCleanup::Off);
    assert_eq!(mode("enabled = true\n"), PhoneCleanup::Off);
    assert_eq!(mode("allow_cleanup_request = false\n"), PhoneCleanup::Off);
    assert_eq!(mode("phone_cleanup = \"off\"\n"), PhoneCleanup::Off);
    assert_eq!(mode("phone_cleanup = \"ask\"\n"), PhoneCleanup::Ask);
    assert_eq!(
        mode("phone_cleanup = \"confirm_on_phone\"\n"),
        PhoneCleanup::ConfirmOnPhone
    );
}

#[test]
fn the_older_key_means_ask_and_compares_equal_to_the_new_one() {
    let old = Settings::parse("allow_cleanup_request = true\n").unwrap();
    let new = Settings::parse("phone_cleanup = \"ask\"\n").unwrap();
    assert_eq!(old.phone_cleanup, PhoneCleanup::Ask);
    // Equal, so applying either does not restart the listener for nothing.
    assert_eq!(old, new);
}

#[test]
fn the_new_key_wins_when_both_are_present() {
    for (text, expected) in [
        (
            "allow_cleanup_request = true\nphone_cleanup = \"off\"\n",
            PhoneCleanup::Off,
        ),
        (
            "allow_cleanup_request = false\nphone_cleanup = \"confirm_on_phone\"\n",
            PhoneCleanup::ConfirmOnPhone,
        ),
        (
            "allow_cleanup_request = true\nphone_cleanup = \"confirm_on_phone\"\n",
            PhoneCleanup::ConfirmOnPhone,
        ),
    ] {
        assert_eq!(mode(text), expected, "{text}");
    }
}

#[test]
fn an_unknown_mode_or_key_is_refused() {
    for text in [
        "phone_cleanup = \"always\"\n",
        "phone_cleanup = true\n",
        "allow_cleanup_request = \"yes\"\n",
        "cleanup = \"ask\"\n",
    ] {
        assert!(
            matches!(Settings::parse(text), Err(Parse::Toml(_))),
            "{text}"
        );
    }
}

#[test]
fn off_writes_no_key_into_a_file_without_one() {
    let text = saved("# my phone\nenabled = false\n", PhoneCleanup::Off);
    assert!(text.contains("# my phone"), "{text}");
    assert!(!text.contains("allow_cleanup_request"), "{text}");
    assert!(!text.contains("phone_cleanup"), "{text}");
}

#[test]
fn confirm_on_phone_takes_the_older_key_and_its_comment() {
    let text = saved(
        "enabled = false\n# about cleanup\nallow_cleanup_request = true\n",
        PhoneCleanup::ConfirmOnPhone,
    );
    assert!(
        text.contains("# about cleanup\nphone_cleanup = \"confirm_on_phone\""),
        "{text}"
    );
    assert!(!text.contains("allow_cleanup_request"), "{text}");
}

#[test]
fn ask_writes_the_older_key_with_the_new_one_s_comment() {
    let text = saved(
        "enabled = false\n# about cleanup\nphone_cleanup = \"confirm_on_phone\"\n",
        PhoneCleanup::Ask,
    );
    assert!(
        text.contains("# about cleanup\nallow_cleanup_request = true"),
        "{text}"
    );
    assert!(!text.contains("phone_cleanup"), "{text}");
    // What an older OFA reads.
    let document: toml::Table = text.parse().unwrap();
    assert_eq!(
        document.get("allow_cleanup_request"),
        Some(&toml::Value::Boolean(true))
    );
}

#[test]
fn off_turns_either_key_off_keeping_its_comment() {
    for start in [
        "enabled = false\n# about cleanup\nphone_cleanup = \"confirm_on_phone\"\n",
        "enabled = false\n# about cleanup\nallow_cleanup_request = true\n",
    ] {
        let text = saved(start, PhoneCleanup::Off);
        assert!(
            text.contains("# about cleanup\nallow_cleanup_request = false"),
            "{text}"
        );
        assert!(!text.contains("phone_cleanup"), "{text}");
    }
}

#[test]
fn a_key_that_keeps_its_name_keeps_its_place() {
    let text = saved(
        "# about cleanup\nallow_cleanup_request = false\nenabled = false\n",
        PhoneCleanup::Ask,
    );
    assert!(
        text.starts_with("# about cleanup\nallow_cleanup_request = true\n"),
        "{text}"
    );
}
