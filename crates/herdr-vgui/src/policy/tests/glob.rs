use super::*;

#[test]
fn literal_patterns_match_only_themselves() {
    assert!(glob_matches("main", "main"));
    assert!(!glob_matches("main", "main2"));
    assert!(!glob_matches("main", "Main"));
    assert!(!glob_matches("main", ""));
    assert!(glob_matches("", ""));
}

#[test]
fn one_star_stays_within_a_segment() {
    assert!(glob_matches("release/*", "release/1.2"));
    assert!(glob_matches("release/*", "release/"));
    assert!(!glob_matches("release/*", "release/1.2/hotfix"));
    assert!(!glob_matches("release/*", "releases/1"));
    assert!(glob_matches("*", "main"));
    assert!(!glob_matches("*", "feature/x"));
    assert!(glob_matches("feat-*-done", "feat-abc-done"));
    assert!(glob_matches("*-x", "a-x"));
}

#[test]
fn two_stars_cross_segments() {
    assert!(glob_matches("release/**", "release/1.2/hotfix"));
    assert!(glob_matches("**", "any/branch/at/all"));
    assert!(glob_matches("**/main", "team/main"));
    assert!(glob_matches("**/main", "main"));
    assert!(glob_matches("release/**/fix", "release/fix"));
    assert!(glob_matches("release/**/fix", "release/a/b/fix"));
    assert!(!glob_matches("release/**/fix", "release/afix"));
    assert!(!glob_matches("**/main", "domain"));
}

#[test]
fn question_mark_is_one_character_but_not_a_slash() {
    assert!(glob_matches("v?", "v1"));
    assert!(!glob_matches("v?", "v12"));
    assert!(!glob_matches("a?b", "a/b"));
}

#[test]
fn long_patterns_stay_fast() {
    let glob = "*a".repeat(60);
    let branch = "a".repeat(59);
    assert!(!glob_matches(&glob, &branch));
    let glob = "**a".repeat(60);
    assert!(glob_matches(&glob, &"a".repeat(200)));
}
