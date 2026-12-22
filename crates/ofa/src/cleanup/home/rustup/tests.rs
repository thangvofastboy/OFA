#![allow(clippy::unwrap_used)]
use super::*;
use std::os::unix::fs::symlink;

mod errors;

const TOOLCHAINS: [&str; 5] = [
    "1.96.1-x86_64-unknown-linux-gnu",
    "1.99.0-x86_64-unknown-linux-gnu",
    "nightly-x86_64-unknown-linux-gnu",
    "stable-x86_64-unknown-linux-gnu",
    "stable-x86_64-unknown-linux-musl",
];

/// A rustup folder holding every one of [`TOOLCHAINS`] and `settings`.
fn rustup(settings: Option<&str>) -> tempfile::TempDir {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    for name in TOOLCHAINS {
        fs::create_dir_all(temp.path().join("toolchains").join(name).join("bin")).unwrap();
    }
    if let Some(settings) = settings {
        fs::write(temp.path().join("settings.toml"), settings).unwrap();
    }
    temp
}

fn names(rustup: &Path) -> Vec<String> {
    unused(rustup).into_iter().map(|(_, name)| name).collect()
}

#[test]
fn the_default_and_override_toolchains_are_not_offered() {
    let temp = rustup(Some(
        r#"default_toolchain = "stable-x86_64-unknown-linux-gnu"
profile = "default"
version = "12"

[overrides]
"/home/u/work/api" = "nightly-x86_64-unknown-linux-gnu"
"#,
    ));
    let found = unused(temp.path());
    assert_eq!(
        names(temp.path()),
        [
            "1.96.1-x86_64-unknown-linux-gnu",
            "1.99.0-x86_64-unknown-linux-gnu",
            "stable-x86_64-unknown-linux-musl",
        ]
    );
    for (path, name) in found {
        assert_eq!(path, temp.path().join("toolchains").join(name));
    }
}

#[test]
fn a_short_name_keeps_every_toolchain_it_stands_for() {
    let temp = rustup(Some("default_toolchain = \"stable\"\n"));
    assert_eq!(
        names(temp.path()),
        [
            "1.96.1-x86_64-unknown-linux-gnu",
            "1.99.0-x86_64-unknown-linux-gnu",
            "nightly-x86_64-unknown-linux-gnu",
        ]
    );
    let kept = Kept(vec!["1.96".to_owned()]);
    assert!(kept.holds("1.96-x86_64-unknown-linux-gnu"));
    assert!(kept.holds("1.96"));
    assert!(!kept.holds("1.96.1-x86_64-unknown-linux-gnu"));
}

#[test]
fn a_missing_bad_or_oversized_settings_file_offers_none() {
    let oversized = format!(
        "default_toolchain = \"stable\"\n#{}\n",
        "x".repeat(usize::try_from(MAX_SETTINGS).unwrap())
    );
    for settings in [
        None,
        Some("default_toolchain = "),
        Some("profile = \"default\"\n"),
        Some("default_toolchain = 1\n"),
        Some("default_toolchain = \"stable\"\n[overrides]\n\"/p\" = 1\n"),
        Some("default_toolchain = \"stable\"\noverrides = \"x\"\n"),
        Some(oversized.as_str()),
    ] {
        let temp = rustup(settings);
        assert!(unused(temp.path()).is_empty(), "{settings:?}");
        assert!(kept(temp.path()).is_err(), "{settings:?}");
    }
}

#[test]
fn a_linked_or_plain_file_toolchain_is_not_offered() {
    let temp = rustup(Some(
        "default_toolchain = \"stable-x86_64-unknown-linux-gnu\"\n",
    ));
    let toolchains = temp.path().join("toolchains");
    for name in TOOLCHAINS {
        fs::remove_dir_all(toolchains.join(name)).unwrap();
    }
    fs::create_dir(temp.path().join("elsewhere")).unwrap();
    symlink(temp.path().join("elsewhere"), toolchains.join("linked")).unwrap();
    fs::write(toolchains.join("file"), b"x").unwrap();
    assert!(unused(temp.path()).is_empty());
}
