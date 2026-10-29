//! The clear-field shortcut in a dialog's text field.
use super::DialogInput;

#[gpui::test]
fn the_clear_shortcut_empties_a_dialog_field(cx: &mut gpui::TestAppContext) {
    let mut input = DialogInput::new("feature/branch".into());
    let shortcut = if cfg!(target_os = "macos") {
        "cmd-shift-backspace"
    } else {
        "ctrl-shift-backspace"
    };
    let key = crate::host_keys::parse(shortcut).unwrap_or_default();
    cx.update(|cx| assert!(input.key(&key, cx)));
    assert_eq!(input.text, "");
}
