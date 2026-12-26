//! The agents grid's default shortcut takes a chord a Herdr custom command
//! may already use. That command is listed as shadowed, not dropped.
use super::*;

#[test]
fn a_custom_command_on_the_agents_grid_chord_is_shown_as_shadowed() {
    let keymap = Keymap::default();
    let chord = default("cmd-alt-g");
    let commands = [custom("grid", &[&chord.replace('-', "+")])];
    let bindings = keymap.custom_bindings(&commands);
    assert_eq!(bindings[0].len(), 1);
    assert_eq!(bindings[0][0].reach, Reach::Shadowed);
    assert!(
        keymap
            .custom_command(&commands, &keystroke(chord), false)
            .is_none()
    );
}
