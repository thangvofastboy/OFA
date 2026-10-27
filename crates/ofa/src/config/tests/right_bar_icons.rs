use super::*;
use gpui::AssetSource as _;

#[test]
fn every_quick_access_icon_ships_with_the_app() -> anyhow::Result<()> {
    for item in RightBarItem::ALL {
        let path = item.icon();
        assert!(crate::icons::Icons.load(path)?.is_some(), "{path}");
    }
    Ok(())
}
