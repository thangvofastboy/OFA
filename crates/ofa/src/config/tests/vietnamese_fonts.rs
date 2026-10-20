use super::*;

fn installed(families: &[&str]) -> Vec<String> {
    families.iter().map(|family| (*family).to_owned()).collect()
}

fn fallbacks(config: &Config) -> Vec<String> {
    config.terminal.fallbacks.clone().unwrap_or_default()
}

#[test]
#[cfg(target_os = "linux")]
fn dejavu_alone_adds_nothing_because_no_installed_family_draws_vietnamese() -> anyhow::Result<()> {
    let mut config = Config::parse("")?;
    config.resolve_fonts_with(
        || installed(&["DejaVu Sans Mono", "DejaVu Sans"]),
        |_| false,
    );
    assert!(fallbacks(&config).is_empty());
    Ok(())
}

#[test]
#[cfg(target_os = "linux")]
fn an_installed_family_that_draws_vietnamese_ends_the_cascade() -> anyhow::Result<()> {
    let mut config = Config::parse("")?;
    config.resolve_fonts_with(
        || installed(&["DejaVu Sans Mono", "Noto Sans Mono", "Liberation Mono"]),
        |_| false,
    );
    // The first of the preferred families wins, not the first installed.
    assert_eq!(fallbacks(&config), ["Noto Sans Mono"]);
    assert_eq!(config.ui.fallbacks, config.terminal.fallbacks);
    Ok(())
}

#[test]
#[cfg(target_os = "linux")]
fn icon_fonts_come_before_the_vietnamese_family_and_it_is_not_listed_twice() -> anyhow::Result<()> {
    let mut config = Config::parse("")?;
    config.resolve_fonts_with(
        || {
            installed(&[
                "DejaVu Sans Mono",
                "Symbols Nerd Font Mono",
                "Noto Sans Mono",
            ])
        },
        |_| false,
    );
    assert_eq!(
        fallbacks(&config),
        ["Symbols Nerd Font Mono", "Noto Sans Mono"]
    );
    Ok(())
}

#[test]
fn a_cascade_the_user_wrote_is_never_extended() -> anyhow::Result<()> {
    let mut config = Config::parse("[terminal]\nfallback = ['Menlo']")?;
    config.resolve_fonts_with(
        || installed(&["Menlo", "Noto Sans Mono", "JetBrains Mono"]),
        |_| false,
    );
    assert_eq!(fallbacks(&config), ["Menlo"]);
    let mut empty = Config::parse("[terminal]\nfallback = []")?;
    empty.resolve_fonts_with(|| installed(&["Menlo", "Noto Sans Mono"]), |_| false);
    assert!(fallbacks(&empty).is_empty());
    Ok(())
}
