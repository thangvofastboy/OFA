use super::*;

#[test]
fn the_aurora_glow_is_off_until_turned_on() -> anyhow::Result<()> {
    assert!(!Config::parse("")?.aurora.show);
    assert!(Config::parse("[aurora]\nshow = true\n")?.aurora.show);
    Ok(())
}

#[test]
fn an_unknown_key_in_the_aurora_table_is_refused() {
    assert!(Config::parse("[aurora]\ncolor = 1\n").is_err());
}
