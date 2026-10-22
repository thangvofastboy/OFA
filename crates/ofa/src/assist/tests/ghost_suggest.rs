use crate::assist::ghost_suggest::suggest_command;

#[test]
fn suggests_git_status_from_partial_input() {
    let suggestion = suggest_command("git st", true, false, false).unwrap();
    assert_eq!(suggestion.completion, "atus");
    assert_eq!(suggestion.full_command(), "git status");
}

#[test]
fn suggests_cargo_commands_when_cargo_is_present() {
    let check = suggest_command("cargo ch", false, true, false).unwrap();
    assert_eq!(check.completion, "eck");
    assert_eq!(check.full_command(), "cargo check");

    let test = suggest_command("cargo t", false, true, false).unwrap();
    assert_eq!(test.completion, "est");
    assert_eq!(test.full_command(), "cargo test");
}

#[test]
fn suggests_npm_commands_when_npm_is_present() {
    let dev = suggest_command("pnpm d", false, false, true).unwrap();
    assert_eq!(dev.completion, "ev");
    assert_eq!(dev.full_command(), "pnpm dev");
}

#[test]
fn suggests_ofa_commands() {
    let remote = suggest_command("ofa rem", false, false, false).unwrap();
    assert_eq!(remote.completion, "ote open");
    assert_eq!(remote.full_command(), "ofa remote open");
}

#[test]
fn returns_none_on_empty_or_unmatched() {
    assert_eq!(suggest_command("", true, true, true), None);
    assert_eq!(
        suggest_command("nonexistent_command_xyz", true, true, true),
        None
    );
}
