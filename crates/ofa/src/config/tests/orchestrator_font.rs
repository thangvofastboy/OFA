use super::*;
use crate::config::fonts::FontFace;

#[test]
fn the_orchestrator_text_is_its_own_size_not_the_terminals() -> anyhow::Result<()> {
    let default = Config::parse("")?;
    assert_eq!(default.orchestrator.size, 14.0);
    let set = Config::parse("[orchestrator]\nsize = 18\n")?;
    assert_eq!(set.orchestrator.size, 18.0);
    assert_eq!(set.terminal.size, default.terminal.size);
    assert_eq!(FontFace::Orchestrator.size(&set), 18.0);
    assert_eq!(FontFace::Orchestrator.name(), "orchestrator");
    Ok(())
}
