use super::*;

mod catalog;
mod danger;
mod render;
mod target;

/// The catalog row `id`; a test naming a missing row fails here.
fn row(id: &str) -> &'static Row {
    find(id).unwrap()
}

/// `id` rendered with `values` in slot order.
fn rendered(id: &str, values: &[&str]) -> Result<Rendered> {
    render(row(id), values)
}

/// A value each slot kind accepts, so every row can be rendered.
fn sample(kind: SlotKind) -> String {
    match kind {
        SlotKind::Choice(options) => options[0].to_owned(),
        SlotKind::Custom { .. } => "list".to_owned(),
        SlotKind::Number { min, .. } => min.to_string(),
        SlotKind::ProfileName | SlotKind::Word => "sample".to_owned(),
        SlotKind::Prose { .. } => "a sample line".to_owned(),
    }
}
