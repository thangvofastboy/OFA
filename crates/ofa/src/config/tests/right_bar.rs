use super::*;

#[test]
fn the_quick_access_bar_is_off_until_turned_on() -> anyhow::Result<()> {
    assert!(!Config::parse("")?.right_bar.show);
    assert!(Config::parse("[right_bar]\nshow = true\n")?.right_bar.show);
    Ok(())
}

#[test]
fn an_unknown_key_in_the_bar_table_is_refused() {
    assert!(Config::parse("[right_bar]\nwidth = 40\n").is_err());
}
