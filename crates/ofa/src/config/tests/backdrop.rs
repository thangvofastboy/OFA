use super::*;
use crate::config::backdrop::Edit;
use std::fs;

/// A path absolute on every platform, which a Unix root path is not on
/// Windows.
fn picture() -> PathBuf {
    env::temp_dir().join("sea.jpg")
}

#[test]
fn the_backdrop_defaults_to_an_opaque_window() -> anyhow::Result<()> {
    for config in [
        Config::default(),
        Config::parse("")?,
        Config::parse(DEFAULT_CONFIG)?,
    ] {
        assert_eq!(config.backdrop, Backdrop::default());
        assert!(!config.backdrop.translucent());
        assert_eq!(config.backdrop.image_path(), None);
    }
    Ok(())
}

#[test]
fn backdrop_keys_parse_and_bad_values_are_refused() -> anyhow::Result<()> {
    // A literal string, so a Windows path's backslashes stay as they are.
    let config = Config::parse(&format!(
        "[backdrop]\nopacity = 0.8\nblur = true\nimage = '{}'\ntint_icons = true\nfit = 'tile'\n",
        picture().display()
    ))?;
    assert_eq!(
        config.backdrop,
        Backdrop {
            opacity: 0.8,
            blur: true,
            image: Some(picture()),
            tint_icons: true,
        }
    );
    assert!(config.backdrop.translucent());
    assert_eq!(config.unknown_keys, ["backdrop.fit"]);
    for (invalid, expected) in [
        ("[backdrop]\nopacity = 1.5\n", "opacity"),
        ("[backdrop]\nopacity = -0.1\n", "opacity"),
        ("[backdrop]\nopacity = nan\n", "opacity"),
        ("[backdrop]\nimage = ''\n", "empty"),
        ("[backdrop]\nimage = 'pictures/sea.jpg'\n", "relative"),
    ] {
        let error = Config::parse(invalid).err().context(invalid)?;
        let matched = match &error {
            Error::Backdrop(crate::backdrop::Error::Opacity) => "opacity",
            Error::Backdrop(crate::backdrop::Error::EmptyImage) => "empty",
            Error::Backdrop(crate::backdrop::Error::RelativeImage) => "relative",
            _ => "other",
        };
        assert_eq!(matched, expected, "{invalid}: {error}");
    }
    assert!(Config::parse("[backdrop]\nblur = 'yes'\n").is_err());
    Ok(())
}

#[test]
fn a_backdrop_image_under_home_resolves_against_it() -> anyhow::Result<()> {
    let config = Config::parse("[backdrop]\nimage = '~/Pictures/sea.jpg'\n")?;
    assert_eq!(
        config.backdrop.image_path(),
        Some(home()?.join("Pictures/sea.jpg"))
    );
    Ok(())
}

#[test]
fn backdrop_edits_round_trip_and_keep_the_rest_of_the_file() -> anyhow::Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("local.toml");
    fs::write(
        &path,
        "# mine\nlayout = 'orca'\n[backdrop]\nopacity = 0.9 # how solid\nfuture = 1\n",
    )?;
    Config::save_backdrop_path(&Edit::Opacity(0.700_000_1), &path)?;
    Config::save_backdrop_path(&Edit::Blur(true), &path)?;
    Config::save_backdrop_path(&Edit::TintIcons(true), &path)?;
    Config::save_backdrop_path(&Edit::Image(Some(picture())), &path)?;
    let text = fs::read_to_string(&path)?;
    assert!(
        text.contains("# mine") && text.contains("future = 1"),
        "{text}"
    );
    assert!(text.contains("opacity = 0.7 # how solid"), "{text}");
    let config = Config::parse(&text)?;
    assert_eq!(
        config.backdrop,
        Backdrop {
            opacity: 0.7,
            blur: true,
            image: Some(picture()),
            tint_icons: true,
        }
    );
    Config::save_backdrop_path(&Edit::Image(None), &path)?;
    assert_eq!(
        Config::parse(&fs::read_to_string(&path)?)?.backdrop.image,
        None
    );
    // A refused edit leaves the file as it was.
    let before = fs::read_to_string(&path)?;
    for edit in [
        Edit::Opacity(f32::NAN),
        Edit::Opacity(2.),
        Edit::Image(Some(PathBuf::new())),
        Edit::Image(Some("relative.png".into())),
    ] {
        assert!(
            Config::save_backdrop_path(&edit, &path).is_err(),
            "{edit:?}"
        );
    }
    assert_eq!(fs::read_to_string(&path)?, before);
    Ok(())
}

/// A new install's overrides name the first built-in picture and show it, and
/// a picture written there is the built-in file, not a copy the user changed.
#[test]
fn a_new_install_starts_with_the_first_built_in_picture() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let local = root.path().join("config-gpui.local.toml");
    fs::write(&local, "")?;
    let folder = root.path().join("backdrops");
    crate::config::backdrop::seed_picture(&local, &folder);
    let config = Config::parse(&fs::read_to_string(&local)?)?;
    assert!(config.backdrop.translucent());
    let image = config
        .backdrop
        .image
        .clone()
        .ok_or(anyhow::anyhow!("no picture"))?;
    assert_eq!(image.parent(), Some(folder.as_path()));
    let rings: &[u8] = include_bytes!("../../../../../assets/backdrops/yin-yang-rings.jpg");
    assert_eq!(fs::read(&image)?, rings);
    Ok(())
}
