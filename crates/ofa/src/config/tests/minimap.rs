use super::*;

#[test]
fn the_minimap_is_off_until_turned_on() -> anyhow::Result<()> {
    assert!(!Config::parse("")?.minimap.show);
    assert!(Config::parse("[minimap]\nshow = true\n")?.minimap.show);
    Ok(())
}

#[test]
fn an_unknown_key_in_the_minimap_table_is_refused() {
    assert!(Config::parse("[minimap]\nlimit = 50\n").is_err());
}
