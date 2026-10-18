//! What is sent to the helper: terminal escapes and control characters
//! removed, well-known secret shapes masked, and the length bounded.

/// Input ready to send.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Clean {
    pub(crate) text: String,
    pub(crate) truncated: bool,
}

/// What replaces a masked secret.
const MASK: &str = "[redacted]";

/// Prefixes of tokens that are masked through the end of the word.
const TOKEN_PREFIXES: [&str; 9] = [
    "ghp_",
    "gho_",
    "ghs_",
    "github_pat_",
    "glpat-",
    "sk-",
    "xoxb-",
    "xoxp-",
    "AKIA",
];

/// Names whose value, after `=` or `:`, is masked.
const SECRET_KEYS: [&str; 6] = ["password", "passwd", "secret", "token", "api_key", "apikey"];

pub(crate) fn sanitize(input: &str, limit: usize) -> Clean {
    let stripped = strip_controls(input);
    let masked: String = stripped
        .lines()
        .map(mask_line)
        .collect::<Vec<_>>()
        .join("\n");
    if masked.len() <= limit {
        return Clean {
            text: masked,
            truncated: false,
        };
    }
    // Keep the end: logs and results say what mattered last.
    let mut start = masked.len() - limit;
    while !masked.is_char_boundary(start) {
        start += 1;
    }
    Clean {
        text: masked[start..].to_owned(),
        truncated: true,
    }
}

/// Drops ANSI escape sequences (CSI and OSC) and control characters other
/// than newline and tab.
fn strip_controls(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.peek() {
                Some('[') => {
                    chars.next();
                    for next in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&next) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(next) = chars.next() {
                        if next == '\u{7}' {
                            break;
                        }
                        if next == '\u{1b}' {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {
                    chars.next();
                }
            },
            '\n' | '\t' => out.push(c),
            '\r' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn mask_line(line: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut mask_next = false;
    for word in line.split(' ') {
        if mask_next && !word.is_empty() {
            words.push(MASK.to_owned());
            mask_next = false;
            continue;
        }
        let lower = word.to_ascii_lowercase();
        if lower == "bearer" || lower == "bearer:" {
            words.push(word.to_owned());
            mask_next = true;
            continue;
        }
        match secret_assignment(word) {
            // `password=` or `token:` with its value in the next word.
            Some(at) if at + 1 == word.len() => {
                words.push(word.to_owned());
                mask_next = true;
            }
            Some(at) => words.push(format!("{}{MASK}", &word[..=at])),
            None => words.push(mask_token(word)),
        }
    }
    words.join(" ")
}

/// The index of the `=` or `:` in a `name=value` word whose name is secret.
fn secret_assignment(word: &str) -> Option<usize> {
    let at = word.find(['=', ':'])?;
    let key = word[..at].trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_');
    let lower = key.to_ascii_lowercase();
    SECRET_KEYS
        .iter()
        .any(|name| lower.ends_with(name))
        .then_some(at)
}

/// The word with a known token shape masked from where it starts.
fn mask_token(word: &str) -> String {
    let start = TOKEN_PREFIXES
        .iter()
        .filter_map(|prefix| word.find(prefix))
        .min();
    match start {
        Some(start) => format!("{}{MASK}", &word[..start]),
        None => word.to_owned(),
    }
}
