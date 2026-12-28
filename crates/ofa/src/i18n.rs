//! Interface language. Labels are written in English in the source and looked
//! up in a Vietnamese table at render time, so switching the language needs
//! no rebuild and an untranslated label still reads in English.
//!
//! - [`tr`] translates a literal label.
//! - [`trf`] translates a template whose `{}` placeholders are filled in
//!   order; a translation may reorder them with `{0}`, `{1}`, and so on.
//! - [`trk`] marks a literal in a `const` table as a key, for a later [`tr`]
//!   on the value when it is shown.
//!
//! `scripts/check-i18n.py` checks that every literal passed to these has an
//! entry in `i18n/vi/*.tsv`, with the same placeholders.
use serde::Deserialize;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

/// The language the interface is shown in, from the `language` config key.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub enum Language {
    #[serde(rename = "en")]
    English,
    #[default]
    #[serde(rename = "vi")]
    Vietnamese,
}

impl Language {
    pub(crate) const ALL: [Self; 2] = [Self::Vietnamese, Self::English];

    /// The value written to the config file.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Vietnamese => "vi",
        }
    }

    /// The language's own name, which reads the same in either interface.
    pub(crate) fn native_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Vietnamese => "Tiếng Việt",
        }
    }
}

/// English until the app applies the config, so tests and fixtures read the
/// labels as written.
static CURRENT: AtomicU8 = AtomicU8::new(0);

pub(crate) fn current() -> Language {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Language::Vietnamese,
        _ => Language::English,
    }
}

/// Set once a normal launch has applied the user's config. Tests, fixtures
/// and the CLI never set it, so their labels stay as written.
static CONFIGURED: AtomicBool = AtomicBool::new(false);

/// Adopts the configured language at launch.
pub(crate) fn init(language: Language) {
    CONFIGURED.store(true, Ordering::Relaxed);
    set(language);
}

/// Follows a reloaded config after [`init`]; true when the language changed,
/// so the caller rebuilds what it drew with the old one.
pub(crate) fn apply(language: Language) -> bool {
    CONFIGURED.load(Ordering::Relaxed) && set(language)
}

fn set(language: Language) -> bool {
    let value = match language {
        Language::English => 0,
        Language::Vietnamese => 1,
    };
    CURRENT.swap(value, Ordering::Relaxed) != value
}

/// One file per area of the interface, so additions land in different files.
const VIETNAMESE: &[&str] = &[
    // keep-sorted start
    include_str!("i18n/vi/chrome.tsv"),
    include_str!("i18n/vi/claude.tsv"),
    include_str!("i18n/vi/claude_commands.tsv"),
    include_str!("i18n/vi/common.tsv"),
    include_str!("i18n/vi/integrations.tsv"),
    include_str!("i18n/vi/menu.tsv"),
    include_str!("i18n/vi/peer.tsv"),
    include_str!("i18n/vi/settings.tsv"),
    include_str!("i18n/vi/tasks.tsv"),
    include_str!("i18n/vi/usage.tsv"),
    include_str!("i18n/vi/window.tsv"),
    include_str!("i18n/vi/work.tsv"),
    // keep-sorted end
];

fn vietnamese() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| parse(VIETNAMESE))
}

/// Reads `english<TAB>translation` lines; `#` starts a comment line, and
/// `\n`, `\t` and `\\` are escapes. The table lives for the whole process.
fn parse(sources: &[&'static str]) -> HashMap<&'static str, &'static str> {
    let mut table = HashMap::new();
    for source in sources {
        for line in source.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((english, translated)) = line.split_once('\t') else {
                continue;
            };
            table.insert(unescape(english), unescape(translated));
        }
    }
    table
}

fn unescape(text: &'static str) -> &'static str {
    if !text.contains('\\') {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    Box::leak(out.into_boxed_str())
}

/// Labels that stay lowercase because they are shown after a number or
/// inside other text: "3 comments", "2 runs", a unit after a figure.
const KEEP_LOWERCASE: &[&str] = &[
    // keep-sorted start
    "bot",
    "cards",
    "cols",
    "comment",
    "comments",
    "credits",
    "day",
    "fork",
    "issues",
    "mo",
    "none found",
    "open issues",
    "open thread",
    "open threads",
    "people",
    "person",
    "points",
    "pull requests",
    "replies",
    "reply",
    "reviews",
    "runs",
    "skills",
    "wk",
    // keep-sorted end
];

/// Words that begin a fragment completing text another label starts, as in
/// "in 5 min" or "on main", which are not labels of their own.
const FRAGMENT_START: &[&str] = &[
    "a", "about", "an", "and", "as", "at", "by", "every", "for", "from", "in", "into", "of", "on",
    "or", "over", "per", "the", "to", "with",
];

/// Whether `english` is a fragment, code, or a figure's unit, which a label's
/// capital letter would only spoil.
fn keeps_lowercase(english: &str) -> bool {
    english.starts_with(|c: char| !c.is_alphabetic())
        || KEEP_LOWERCASE.contains(&english)
        || english
            .split(' ')
            .next()
            .is_some_and(|word| FRAGMENT_START.contains(&word))
        || english.contains(['@', '_', '/', '=', ':'])
        || ["e.g.", "git ", "commit ", "h j k l", "github_"]
            .iter()
            .any(|prefix| english.starts_with(prefix))
}

/// `text` with its first letter in capitals, kept for the whole process so
/// the answer can be a `&'static str` like the table's own.
fn capitalized(text: &'static str) -> &'static str {
    static CACHE: OnceLock<Mutex<HashMap<&'static str, &'static str>>> = OnceLock::new();
    let Some(first) = text.chars().next().filter(|c| c.is_lowercase()) else {
        return text;
    };
    let Ok(mut cache) = CACHE.get_or_init(Mutex::default).lock() else {
        return text;
    };
    cache.entry(text).or_insert_with(|| {
        let upper: String = first.to_uppercase().chain(text.chars().skip(1)).collect();
        Box::leak(upper.into_boxed_str())
    })
}

/// A label shown on its own starts with a capital letter. Only a normal
/// launch does this: tests, fixtures and the CLI read labels as written.
fn shown(english: &str, text: &'static str) -> &'static str {
    if CONFIGURED.load(Ordering::Relaxed) && !keeps_lowercase(english) {
        capitalized(text)
    } else {
        text
    }
}

/// The Vietnamese text for `english`, whatever the app's own language: for
/// the phone, which asks for its own, and for tests that check an entry exists.
pub(crate) fn vietnamese_of(english: &'static str) -> &'static str {
    lookup(Language::Vietnamese, english)
}

fn lookup(language: Language, english: &'static str) -> &'static str {
    let text = match language {
        Language::English => english,
        Language::Vietnamese => vietnamese().get(english).copied().unwrap_or(english),
    };
    shown(english, text)
}

/// The label in the current language.
pub(crate) fn tr(english: &'static str) -> &'static str {
    lookup(current(), english)
}

/// [`tr`] for a label held in an owned string, such as a menu name built
/// from a literal; `None` when it is shown as written.
pub(crate) fn tr_str(english: &str) -> Option<&'static str> {
    match current() {
        Language::English => None,
        Language::Vietnamese => vietnamese()
            .get(english)
            .copied()
            .map(|text| shown(english, text)),
    }
}

/// Marks a `const` table's literal as a translation key; show it with [`tr`].
pub(crate) const fn trk(english: &'static str) -> &'static str {
    english
}

/// The template in the current language with its placeholders filled in.
pub(crate) fn trf(english: &'static str, args: &[&dyn Display]) -> String {
    fill(lookup(current(), english), args)
}

/// Replaces `{}` with the next argument and `{N}` with argument `N`; `{{` and
/// `}}` stand for literal braces.
fn fill(template: &str, args: &[&dyn Display]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(template.len() + 16 * args.len());
    let mut next = 0;
    let mut rest = template;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            out.push_str(&tail[..1]);
            rest = &tail[2..];
            continue;
        }
        if let Some(close) = tail.find('}').filter(|_| tail.starts_with('{')) {
            let inside = &tail[1..close];
            let index = if inside.is_empty() {
                next += 1;
                Some(next - 1)
            } else {
                inside.parse::<usize>().ok()
            };
            if let Some(arg) = index.and_then(|index| args.get(index)) {
                let _ = write!(out, "{arg}");
                rest = &tail[close + 1..];
                continue;
            }
        }
        out.push_str(&tail[..1]);
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests;
