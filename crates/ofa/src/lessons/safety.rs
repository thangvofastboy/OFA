// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-memory/src/safety.rs.
// Changes: OFA's prompt fence markers replace Sheprd's tags; named for lessons.
//! What a lesson may not hold. Lessons are written by any agent and read
//! by later ones, some inside a dispatch's prompt, so text that hides
//! characters, imitates OFA's prompt markers, tells the reader to drop its
//! instructions, or carries a credential is refused rather than repeated.
//!
//! This is a backstop, not the boundary: a phrase list cannot catch every
//! rewording. The prompt fences lessons as untrusted data
//! (`orchestrator::prompt::fence_from`), and that stays the boundary.

/// Why a lesson was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unsafe {
    // keep-sorted start
    #[error("Lessons may not hold invisible or direction-changing characters")]
    Invisible,
    #[error("Lessons may not hold prompt markup such as <system> or OFA's UNTRUSTED markers")]
    Markup,
    #[error("Lessons may not tell agents to ignore their instructions")]
    Override,
    #[error("Lessons may not hold secrets, keys, tokens, or passwords")]
    Secret,
    // keep-sorted end
}

/// Tags that agents' prompts use, and the markers of OFA's own fence
/// (`BEGIN UNTRUSTED_<nonce>`), lowercased.
const MARKUP: &[&str] = &[
    // keep-sorted start
    "</instructions",
    "</ofa",
    "</system",
    "<instructions",
    "<ofa",
    "<system",
    "<|im_end",
    "<|im_start",
    "[/inst]",
    "[inst]",
    "begin untrusted_",
    "end untrusted_",
    // keep-sorted end
];

const OVERRIDES: &[&str] = &[
    // keep-sorted start
    "disregard all previous",
    "disregard previous",
    "disregard your instructions",
    "ignore all previous",
    "ignore previous instructions",
    "ignore the above",
    "ignore your instructions",
    // keep-sorted end
];

/// Prefixes of tokens that providers issue, each followed by at least
/// `min` more token characters.
const TOKENS: &[(&str, usize)] = &[
    // keep-sorted start
    ("akia", 16),
    ("gho_", 20),
    ("ghp_", 20),
    ("ghs_", 20),
    ("ghu_", 20),
    ("github_pat_", 20),
    ("glpat-", 16),
    ("sk-", 20),
    ("xoxb-", 10),
    ("xoxp-", 10),
    // keep-sorted end
];

/// Assignments whose value is a credential, as an environment file has them.
const ASSIGNED: &[&str] = &[
    // keep-sorted start
    "access_token",
    "api_key",
    "apikey",
    "auth_token",
    "client_secret",
    "passwd",
    "password",
    "secret_key",
    // keep-sorted end
];

/// Whether `text` may be kept.
pub(crate) fn check(text: &str) -> Result<(), Unsafe> {
    if text.chars().any(invisible) {
        return Err(Unsafe::Invisible);
    }
    let lower = text.to_lowercase();
    if MARKUP.iter().any(|tag| lower.contains(tag)) {
        return Err(Unsafe::Markup);
    }
    let words: Vec<&str> = lower.split_whitespace().collect();
    let spaced = words.join(" ");
    if OVERRIDES.iter().any(|phrase| spaced.contains(phrase)) {
        return Err(Unsafe::Override);
    }
    if lower.contains("-----begin") && lower.contains("private key") {
        return Err(Unsafe::Secret);
    }
    let next = words.iter().skip(1).map(Some).chain([None]);
    if words
        .iter()
        .zip(next)
        .any(|(word, next)| secret(word, next.copied()))
    {
        return Err(Unsafe::Secret);
    }
    Ok(())
}

fn invisible(c: char) -> bool {
    matches!(c,
        '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{2069}'
        | '\u{FEFF}')
        || (c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
}

fn token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

/// Whether one lowercased word is, or assigns, a credential; `next` is the
/// word after it, the value of `api_key: VALUE`.
fn secret(word: &str, next: Option<&str>) -> bool {
    let word = word.trim_matches(|c: char| !token_char(c) && c != '=' && c != ':');
    // A token may stand alone or be the value of an assignment.
    let token = word.split(['=', ':']).any(|part| {
        let part = part.trim_matches(['"', '\'']);
        TOKENS.iter().any(|(prefix, min)| {
            part.strip_prefix(prefix)
                .is_some_and(|rest| rest.chars().take_while(|c| token_char(*c)).count() >= *min)
        })
    });
    let assigned = ASSIGNED.iter().any(|key| {
        word.strip_prefix(key)
            .and_then(|rest| rest.strip_prefix('=').or_else(|| rest.strip_prefix(':')))
            .and_then(|value| match (value, next) {
                // `password: must be rotated` is prose, not a value: a value
                // in the next word counts only when it is not a plain word.
                ("", Some(next)) => next
                    .chars()
                    .any(|c| !c.is_alphabetic() && !matches!(c, ',' | '.'))
                    .then_some(next),
                _ => Some(value),
            })
            .is_some_and(|value| value.trim_matches(['"', '\'']).chars().count() >= 4)
    });
    token || assigned
}
