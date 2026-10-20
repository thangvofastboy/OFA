//! Accent folding for search, so "tieng viet" finds "Tiếng Việt". Each
//! precomposed Vietnamese letter maps to one ASCII letter, one char for one
//! char and case kept, so an index into the folded text is an index into the
//! original. A base letter followed by a separate combining mark is left as it
//! is: keyboards and IMEs type precomposed letters.

#[cfg(test)]
mod tests;

/// Lowercase Vietnamese letters, and the ASCII letter each folds to.
const FROM: &str = "àáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵ";
const TO: &str = "aaaaaaaaaaaaaaaaadeeeeeeeeeeeiiiiiooooooooooooooooouuuuuuuuuuuyyyyy";

/// `c` without its Vietnamese diacritic; any other char is returned as is.
pub(crate) fn fold_char(c: char) -> char {
    if c.is_ascii() {
        return c;
    }
    let mut lower = c.to_lowercase();
    let (Some(base), None) = (lower.next(), lower.next()) else {
        return c;
    };
    let Some(position) = FROM.chars().position(|from| from == base) else {
        return c;
    };
    let Some(plain) = TO.chars().nth(position) else {
        return c;
    };
    if c.is_uppercase() {
        plain.to_ascii_uppercase()
    } else {
        plain
    }
}

/// `text` with every Vietnamese letter folded to its ASCII base.
pub(crate) fn fold(text: &str) -> String {
    text.chars().map(fold_char).collect()
}
