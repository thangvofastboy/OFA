#![allow(clippy::unwrap_used)]
use super::*;

#[test]
fn folders_exclude_everything_under_them_and_globs_match_names_or_paths() {
    let matcher = Matcher::new([
        "vendor/",
        "./var/cache",
        "*.min.js",
        "public/build/*.map",
        "",
    ]);
    assert!(matcher.excludes("vendor"));
    assert!(matcher.excludes("vendor/symfony/x.php"));
    assert!(
        !matcher.excludes("vendors/x.php"),
        "a folder, not a prefix of a name"
    );
    assert!(matcher.excludes("var/cache/dev/a.php"));
    assert!(!matcher.excludes("var/log/a.log"));
    assert!(
        matcher.excludes("assets/app.min.js"),
        "a name glob, anywhere"
    );
    assert!(!matcher.excludes("assets/app.js"));
    assert!(matcher.excludes("public/build/app.js.map"));
    assert!(!matcher.excludes("public/app.js.map"));
    assert!(!Matcher::default().excludes("anything"));
}

#[test]
fn globs_take_any_run_or_one_character() {
    assert!(glob(b"*.php", b"a.php"));
    assert!(glob(b"a?c", b"abc"));
    assert!(glob(b"*", b""));
    assert!(glob(b"a*b*c", b"axxbyyc"));
    assert!(!glob(b"a*b*c", b"axxbyy"));
    assert!(!glob(b"?", b""));
}

#[gpui::test]
fn toggling_excludes_then_includes_again(cx: &mut gpui::TestAppContext) {
    let root = std::env::temp_dir().join("project");
    cx.update(|cx| {
        assert!(Exclusions::toggle(cx, &root, "var/cache/"));
        assert_eq!(Exclusions::patterns(cx, &root), ["var/cache"]);
        assert!(Exclusions::matcher(cx, &root).excludes("var/cache/x"));
        assert!(
            !Exclusions::toggle(cx, &root, "var/cache"),
            "included again"
        );
        assert!(Exclusions::patterns(cx, &root).is_empty());
        assert!(!Exclusions::toggle(cx, &root, "  "), "nothing to exclude");
    });
}
