//! Text from a daemon, a device or a peer, shown in a confirm or a label:
//! bounded, printable, and free of the invisible characters that could hide
//! or reorder what a confirm says.

#[cfg(test)]
mod tests;

/// Whether `character` is invisible formatting: a Unicode format character
/// (general category Cf, which holds the zero-width and bidirectional
/// controls) or a line or paragraph separator.
fn invisible(character: char) -> bool {
    matches!(
        character,
        '\u{00AD}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08E2}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0001}'
            | '\u{E0020}'..='\u{E007F}'
    )
}

fn shown(character: char) -> char {
    if character.is_control() || invisible(character) {
        ' '
    } else {
        character
    }
}

/// `text` with control and invisible formatting characters replaced by
/// spaces, at most `max` characters.
pub(crate) fn printable(text: &str, max: usize) -> String {
    text.chars().map(shown).take(max).collect()
}

/// [`printable`], trimmed, ending in `…` when it was cut, so a confirm never
/// shows part of a text as if it were all of it.
pub(crate) fn excerpt(text: &str, max: usize) -> String {
    let cleaned: String = text.chars().map(shown).collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() <= max {
        return trimmed.to_owned();
    }
    let mut cut: String = trimmed.chars().take(max.saturating_sub(1)).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}
