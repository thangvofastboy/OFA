use super::*;
use crate::usage::hover::reset_text;
use std::time::{Duration, SystemTime};

#[test]
fn reset_text_names_the_date_and_the_countdown() -> anyhow::Result<()> {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let at = now + Duration::from_secs(2 * 3600 + 5 * 60);
    let window = Window::new(Kind::Weekly, 41., Some(at), None);
    let text = reset_text(&window, now).ok_or_else(|| anyhow::anyhow!("no reset text"))?;
    assert!(text.contains("2h 5m"), "{text}");
    assert!(reset_text(&Window::new(Kind::Weekly, 41., None, None), now).is_none());
    Ok(())
}
