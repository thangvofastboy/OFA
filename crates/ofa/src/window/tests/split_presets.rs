use crate::config::{Density, LayoutMode, Style};

#[test]
fn layout_presets_cycle_and_format_cleanly() {
    let list = LayoutMode::Classic {
        density: Density::Comfortable,
        style: Style::Rounded,
    };
    let card = LayoutMode::Orca;
    let compact = LayoutMode::Classic {
        density: Density::Compact,
        style: Style::Rounded,
    };

    assert_eq!(list.name(), "comfortable-rounded");
    assert_eq!(card.name(), "orca");
    assert_eq!(compact.name(), "compact-rounded");

    // All presets parse back from their canonical names
    assert_eq!(LayoutMode::try_from("comfortable-rounded").ok(), Some(list));
    assert_eq!(LayoutMode::try_from("orca").ok(), Some(card));
    assert_eq!(LayoutMode::try_from("compact-rounded").ok(), Some(compact));
    assert_eq!(
        LayoutMode::try_from("minimal").ok(),
        Some(LayoutMode::Minimal)
    );
    assert_eq!(
        LayoutMode::try_from("devices").ok(),
        Some(LayoutMode::Devices)
    );
}
