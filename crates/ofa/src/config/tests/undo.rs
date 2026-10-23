use super::*;

#[test]
fn no_extra_patterns_until_listed() -> anyhow::Result<()> {
    assert!(Config::parse("")?.undo.patterns.is_empty());
    let parsed = Config::parse("[undo]\npatterns = [\"terraform destroy\"]\n")?;
    assert_eq!(parsed.undo.patterns, ["terraform destroy"]);
    Ok(())
}

#[test]
fn an_unknown_key_in_the_undo_table_is_refused() {
    assert!(Config::parse("[undo]\nmode = \"strict\"\n").is_err());
}
