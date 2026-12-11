use super::*;

#[test]
fn the_app_interface_draws_the_sidebar_and_tabs_in_the_interface_face() -> anyhow::Result<()> {
    let terminal = Config::parse("")?;
    assert_eq!(terminal.interface, Interface::Terminal);
    let app = Config::parse("interface = \"app\"\n[ui]\nfamily = \"Inter\"\n")?;
    assert!(app.interface.is_app());
    assert_eq!(app.sidebar.family, "Inter");
    assert_eq!(app.tabs.family, "Inter");
    // The terminal keeps its own face.
    assert_eq!(app.terminal.family, terminal.terminal.family);
    // A family set for the sidebar or the tabs stays theirs.
    let own = Config::parse(
        "interface = \"app\"\n[ui]\nfamily = \"Inter\"\n[sidebar]\nfamily = \"Iosevka\"\n",
    )?;
    assert_eq!(own.sidebar.family, "Iosevka");
    assert_eq!(own.tabs.family, "Inter");
    // The terminal interface leaves every face as configured.
    let classic = Config::parse("[ui]\nfamily = \"Inter\"\n")?;
    assert_eq!(classic.sidebar.family, terminal.sidebar.family);
    Ok(())
}

#[test]
fn the_quick_switch_goes_to_the_other_interface() {
    assert_eq!(Interface::Terminal.other(), Interface::App);
    assert_eq!(Interface::App.other(), Interface::Ide);
    assert_eq!(Interface::Ide.other(), Interface::Terminal);
}

#[test]
fn the_ide_interface_has_the_app_chrome_without_opening_chats() -> anyhow::Result<()> {
    let ide = Config::parse("interface = \"ide\"\n")?;
    assert_eq!(ide.interface, Interface::Ide);
    assert!(ide.interface.is_app());
    assert!(!ide.interface.chat_by_default());
    assert!(Interface::App.chat_by_default());
    assert!(!Interface::Terminal.is_app());
    Ok(())
}
