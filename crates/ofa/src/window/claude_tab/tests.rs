use super::*;

#[test]
fn the_typed_line_is_fixed_text_a_shell_cannot_misread() {
    for command in [ClaudeCommand::Mods, ClaudeCommand::Tutien] {
        let line = command.line();
        assert!(line.starts_with("claude /"));
        assert!(
            !line.contains(['\'', '"', '\\', ';', '&', '|', '$', '`', '\n']),
            "{line:?}"
        );
    }
}

#[test]
fn the_tab_is_made_in_the_workspace_and_in_the_checkout_when_there_is_one() {
    let with = tab_params("w1", Some("/home/u/project"), ClaudeCommand::Mods.label());
    assert_eq!(with["workspace_id"], "w1");
    assert_eq!(with["cwd"], "/home/u/project");
    assert_eq!(with["label"], "claude /mods");
    assert_eq!(with["focus"], true);
    let without = tab_params("w1", None, ClaudeCommand::Tutien.label());
    assert!(without.get("cwd").is_none());
    assert_eq!(without["label"], "claude /tutien");
}
