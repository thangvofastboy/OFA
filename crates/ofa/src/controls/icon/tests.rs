use super::*;
use core::prelude::v1::test;

#[test]
fn every_command_icon_is_a_bundled_svg() {
    use gpui::AssetSource as _;
    let mut shown = 0;
    for info in crate::controls::COMMANDS {
        let Some(icon) = info.command.icon() else {
            continue;
        };
        shown += 1;
        assert!(icon.ends_with(".svg"), "{}: {icon}", info.name);
        // Embedded in the binary, as the app loads it.
        let loaded = crate::icons::Icons.load(icon).ok().flatten();
        assert!(loaded.is_some(), "{}: {icon} is not embedded", info.name);
    }
    assert!(shown > 0, "no command has an icon");
}

#[test]
fn opposite_moves_point_opposite_ways() {
    assert_eq!(Command::Back.icon(), Some("icons/arrow-left.svg"));
    assert_eq!(Command::Forward.icon(), Some("icons/arrow-right.svg"));
    // Moving focus between panes has no icon that would not mislead.
    assert_eq!(Command::FocusLeft.icon(), None);
}
