//! The look the phone takes from the computer: the frontmost window's theme,
//! corner radius and backdrop, in the overview.
use crate::config::{Config, Theme, colors};
use crate::remote::{
    api::Backend,
    look::{self, FileChecks, Shown},
    pump::{Answer, AppBackend, Job},
};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};

fn theme(name: &str) -> Theme {
    Theme::builtin(name).unwrap()
}

fn is_hex(text: &str, digits: usize) -> bool {
    text.len() == digits
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// A config showing `picture` at `opacity`.
fn with_picture(picture: &Path, opacity: f32) -> Config {
    let mut config = Config::default();
    config.backdrop.image = Some(picture.to_owned());
    config.backdrop.opacity = opacity;
    config
}

fn picture(dir: &tempfile::TempDir) -> std::path::PathBuf {
    let path = dir.path().join("sea.jpg");
    std::fs::write(&path, b"not really a picture").unwrap();
    path
}

#[test]
fn every_builtin_theme_gives_hex_colours_its_light_flag_and_a_stable_revision() {
    let config = Config::default();
    let mut revisions = HashSet::new();
    for &name in Theme::BUILTIN_NAMES {
        let theme = theme(name);
        let shown = Shown::of(&theme, &config);
        let look = look::of(&shown, None);
        let colors = look["colors"].as_object().unwrap();
        for key in [
            "background",
            "surface",
            "active",
            "foreground",
            "muted",
            "subtext",
            "primary",
            "primary_wash",
            "on_primary",
            "danger",
            "warning",
            "good",
        ] {
            let hex = colors[key]
                .as_str()
                .unwrap_or_else(|| panic!("{name} {key}"));
            let digits = hex.strip_prefix('#').unwrap();
            assert!(is_hex(digits, 6), "{name} {key} {hex}");
        }
        assert_eq!(look["light"], colors::light(&theme), "{name}");
        assert_eq!(look["backdrop"], Value::Null, "{name}");
        assert_eq!(look["corner_radius"], 100);
        let revision = look["revision"].as_str().unwrap();
        assert!(is_hex(revision, 16), "{name} {revision}");
        assert_eq!(look::of(&shown, None)["revision"], revision, "{name}");
        assert!(
            revisions.insert(revision.to_owned()),
            "{name} repeats a revision"
        );
    }
}

#[test]
fn light_themes_say_so() {
    let config = Config::default();
    for name in ["Catppuccin Latte", "GitHub Light", "Porcelain"] {
        assert_eq!(
            look::of(&Shown::of(&theme(name), &config), None)["light"],
            true
        );
    }
    for name in ["Default", "Nord", "SaaS OFA"] {
        assert_eq!(
            look::of(&Shown::of(&theme(name), &config), None)["light"],
            false
        );
    }
}

#[test]
fn good_is_ansi_green_and_on_primary_reads_on_the_accent() {
    let theme = theme("Nord");
    let look = look::of(&Shown::of(&theme, &Config::default()), None);
    assert_eq!(look["colors"]["good"], colors::format(theme.palette[2]));
    assert_eq!(
        look["colors"]["on_primary"],
        colors::format(theme.text_on(theme.primary()))
    );
}

#[test]
fn the_revision_changes_with_the_radius_the_picture_and_its_opacity() {
    let dir = tempfile::tempdir().unwrap();
    let path = picture(&dir);
    let theme = theme("SaaS OFA");
    let files = FileChecks::default();
    let stamp = files.check(&path, Instant::now()).unwrap();
    let revision = |config: &Config, stamp| {
        look::of(&Shown::of(&theme, config), stamp)["revision"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let plain = revision(&Config::default(), None);
    let rounder = Config {
        corner_radius: 150,
        ..Config::default()
    };
    assert_ne!(revision(&rounder, None), plain);
    let shown = revision(&with_picture(&path, 0.75), Some(&stamp));
    assert_ne!(shown, plain);
    assert_ne!(revision(&with_picture(&path, 0.5), Some(&stamp)), shown);

    std::fs::write(&path, b"another picture, longer than the first").unwrap();
    let later = FileChecks::default().check(&path, Instant::now()).unwrap();
    assert_ne!(later.revision(), stamp.revision());
    assert_ne!(revision(&with_picture(&path, 0.75), Some(&later)), shown);
}

#[test]
fn an_opaque_window_has_no_backdrop_even_with_a_picture_set() {
    let dir = tempfile::tempdir().unwrap();
    let path = picture(&dir);
    let stamp = FileChecks::default().check(&path, Instant::now()).unwrap();
    let opaque = Shown::of(&theme("Default"), &with_picture(&path, 1.));
    assert_eq!(opaque.picture(), None);
    assert_eq!(look::of(&opaque, Some(&stamp))["backdrop"], Value::Null);

    let shown = Shown::of(&theme("Default"), &with_picture(&path, 0.8));
    let backdrop = &look::of(&shown, Some(&stamp))["backdrop"];
    assert_eq!(
        backdrop["opacity"],
        json!(0.8),
        "rounded, not 0.800000011920929"
    );
    assert!(is_hex(backdrop["revision"].as_str().unwrap(), 16));
    assert!(
        !backdrop.to_string().contains("sea.jpg"),
        "the path stays here"
    );
}

#[test]
fn the_look_stays_under_a_kibibyte() {
    let dir = tempfile::tempdir().unwrap();
    let path = picture(&dir);
    let stamp = FileChecks::default().check(&path, Instant::now()).unwrap();
    let config = with_picture(&path, 0.75);
    for &name in Theme::BUILTIN_NAMES {
        let look = look::of(&Shown::of(&theme(name), &config), Some(&stamp));
        assert!(look["backdrop"].is_object(), "{name}");
        let size = look.to_string().len();
        assert!(size < 1024, "{name}: {size} bytes");
    }
}

#[test]
fn a_check_is_reused_for_a_moment_and_only_for_the_same_picture() {
    let dir = tempfile::tempdir().unwrap();
    let path = picture(&dir);
    let other = dir.path().join("hills.jpg");
    std::fs::write(&other, b"hills").unwrap();
    let files = FileChecks::default();
    let now = Instant::now();
    let first = files.check(&path, now).unwrap();
    std::fs::write(&path, b"changed on disk, and longer than before").unwrap();
    assert_eq!(
        files.check(&path, now + Duration::from_secs(1)).unwrap(),
        first
    );
    assert_ne!(
        files
            .check(&other, now + Duration::from_secs(1))
            .unwrap()
            .revision(),
        first.revision(),
        "another path is checked at once"
    );
    let later = files.check(&path, now + Duration::from_secs(1)).unwrap();
    assert_ne!(later, first, "switching back checks again");
    assert_eq!(
        files.check(&path, now + Duration::from_secs(4)).unwrap(),
        later
    );
}

#[test]
fn a_missing_picture_fails_without_naming_it_and_the_failure_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("secret-holiday.jpg");
    let files = FileChecks::default();
    let now = Instant::now();
    let error = files.check(&path, now).unwrap_err();
    assert!(
        matches!(&error, look::Error::Check(source) if source.kind() == std::io::ErrorKind::NotFound)
    );
    assert!(!error.to_string().contains("secret-holiday"));
    std::fs::write(&path, b"now here").unwrap();
    assert!(
        files.check(&path, now + Duration::from_secs(1)).is_err(),
        "kept"
    );
    assert!(files.check(&path, now + Duration::from_secs(3)).is_ok());
    let remote: crate::remote::Error = error.into();
    assert!(matches!(remote, crate::remote::Error::Look(_)));
}

/// The overview as the backend gives it when the UI thread answers with
/// `look` and `overview`. claude-swap is looked for in an empty home, not
/// the real one.
fn backend_overview(look: Option<Shown>, overview: Value) -> Value {
    let home = tempfile::tempdir().unwrap();
    let (jobs, calls) = mpsc::sync_channel::<Job>(1);
    std::thread::spawn(move || {
        if let Ok(job) = calls.recv() {
            let _ = job.reply.send(Ok(Answer::Overview { look, overview }));
        }
    });
    AppBackend::new(jobs, Some(home.path().to_owned()))
        .overview()
        .unwrap()
}

/// The overview when the window shows `config`.
fn overview_showing(config: &Config) -> Value {
    backend_overview(Some(Shown::of(&theme("SaaS OFA"), config)), json!({}))
}

#[test]
fn the_overview_carries_the_frontmost_windows_look() {
    let shown = Shown::of(&theme("Porcelain"), &Config::default());
    let overview = backend_overview(Some(shown.clone()), json!({ "agents": [] }));
    assert_eq!(overview["look"], look::of(&shown, None));
    assert_eq!(overview["look"]["light"], true);
    assert_eq!(overview["agents"], json!([]));
    assert_eq!(
        overview["profiles"],
        Value::Null,
        "no claude-swap in the empty home"
    );
}

#[test]
fn without_a_window_the_overview_says_no_look() {
    assert_eq!(backend_overview(None, json!({}))["look"], Value::Null);
}

#[test]
fn the_overview_checks_the_picture_and_a_missing_one_only_drops_the_backdrop() {
    let dir = tempfile::tempdir().unwrap();
    let path = picture(&dir);
    let shown = overview_showing(&with_picture(&path, 0.75));
    let revision = shown["look"]["backdrop"]["revision"].as_str().unwrap();
    assert!(is_hex(revision, 16), "{revision}");
    assert_eq!(shown["look"]["backdrop"]["opacity"], json!(0.75));

    let missing = overview_showing(&with_picture(&dir.path().join("gone.jpg"), 0.75));
    assert_eq!(missing["look"]["backdrop"], Value::Null);
    assert!(missing["look"]["revision"].is_string());
}
