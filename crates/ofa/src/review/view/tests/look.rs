//! A diff's lines take GitHub's colours, whatever the theme.
use crate::{config::Theme, review::diff::Kind, review::view::look::look};

#[test]
fn changes_are_green_and_red_in_every_theme() {
    let themes: Vec<Theme> = Theme::BUILTIN_NAMES
        .iter()
        .filter_map(|name| Theme::builtin(name))
        .collect();
    assert!(themes.len() > 1);
    let first = &themes[0];
    for theme in &themes {
        for kind in [Kind::Added, Kind::Removed, Kind::Hunk] {
            let (here, there) = (look(theme, kind), look(first, kind));
            assert_eq!(
                (here.line, here.gutter, here.words),
                (there.line, there.gutter, there.words)
            );
        }
    }
    let added = look(first, Kind::Added);
    let removed = look(first, Kind::Removed);
    assert!(added.line.unwrap().g > added.line.unwrap().r, "green");
    assert!(removed.line.unwrap().r > removed.line.unwrap().g, "red");
    for look in [added, removed] {
        let (line, gutter, words) = (
            look.line.unwrap(),
            look.gutter.unwrap(),
            look.words.unwrap(),
        );
        assert!(
            line.a < gutter.a && gutter.a < words.a,
            "numbers and words stand out"
        );
    }
    assert_eq!(look(first, Kind::Context).line, None);
}
