//! A row's text from its slot values (argument rules 1 and 2, and the Custom
//! row), then the final text judged on its own words (rules 3 and 4).
//!
//! claude-swap's `toArgv` splits on JavaScript `\s` and tutien's `tokens`
//! also treats a quoted string as one argument, so a value holding a space,
//! a quote, a leading `-` or a subcommand word could change which command
//! runs. Every typed word is therefore kept to an ASCII set, split on the
//! ASCII space alone.
use super::{Danger, Error, Group, Result, Row, Slot, SlotKind};

/// The exact text to type, and how it must be confirmed and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rendered {
    pub(crate) danger: Danger,
    /// PC-local: refused for the phone and for SSH hosts.
    pub(crate) host_desktop: bool,
    /// Refused unless the agent is idle or done.
    pub(crate) idle_only: bool,
    pub(crate) text: String,
}

/// `row`'s text with `values` filled into its slots, in slot order. A Custom
/// row is always destructive, whatever it types.
pub(crate) fn render(row: &Row, values: &[impl AsRef<str>]) -> Result<Rendered> {
    let mut values = values.iter().map(|value| value.as_ref());
    let mut slots = row.slots.iter();
    let mut words = Vec::new();
    // One pass over the template: a value is never searched for placeholders.
    for part in row.template.split(' ') {
        let Some(name) = part
            .strip_prefix('{')
            .and_then(|rest| rest.strip_suffix('}'))
        else {
            words.push(part.to_owned());
            continue;
        };
        let slot = slots
            .next()
            .filter(|slot| slot.name == name)
            .ok_or(Error::Template { row: row.id })?;
        let value = values
            .next()
            .ok_or(Error::MissingValue { slot: slot.name })?;
        words.push(filled(row, slot, value)?);
    }
    if slots.next().is_some() {
        return Err(Error::Template { row: row.id });
    }
    if values.next().is_some() {
        return Err(Error::ExtraValue { row: row.id });
    }
    let mut rendered = judge(row.group, words.join(" "))?;
    if row.is_custom() {
        rendered.danger = Danger::Destructive;
    }
    Ok(rendered)
}

/// Refuses `text` when its subcommand is excluded, and reads its danger and
/// idle rule from its words.
pub(super) fn judge(group: Group, text: String) -> Result<Rendered> {
    let words = group.words();
    let rest: Vec<&str> = text.split(' ').skip(1).collect();
    let first = rest.first().copied().unwrap_or_default();
    if let Some(word) = words
        .excluded
        .iter()
        .find(|word| word.eq_ignore_ascii_case(first))
    {
        return Err(Error::Excluded {
            word: (*word).to_owned(),
        });
    }
    // Only the exact text, as the plugin matches it: anything after the
    // allowed word would be stored as part of the command.
    if let Some((word, _)) = words.excluded_except.iter().find(|(word, allowed)| {
        word.eq_ignore_ascii_case(first)
            && !matches!(rest.as_slice(), [got, next] if got == word && allowed.contains(next))
    }) {
        return Err(Error::Excluded {
            word: (*word).to_owned(),
        });
    }
    Ok(Rendered {
        danger: danger_of(group, &rest),
        host_desktop: opens_on_host(group, first),
        idle_only: waits_for_idle(group, &rest),
        text,
    })
}

/// How the words after the prefix must be confirmed.
pub(super) fn danger_of(group: Group, rest: &[&str]) -> Danger {
    let words = group.words();
    if rest.iter().any(|word| word.eq_ignore_ascii_case("--force"))
        || leads_with_any(words.destructive, rest)
    {
        Danger::Destructive
    } else if leads_with_any(words.confirm, rest) {
        Danger::Confirm
    } else {
        Danger::None
    }
}

/// Whether a command starting with `first` is PC-local.
pub(super) fn opens_on_host(group: Group, first: &str) -> bool {
    group
        .words()
        .host_desktop
        .iter()
        .any(|word| word.eq_ignore_ascii_case(first))
}

/// Whether the words after the prefix name a command refused unless the
/// agent is idle or done.
pub(super) fn waits_for_idle(group: Group, rest: &[&str]) -> bool {
    let first = rest.first().copied().unwrap_or_default();
    // claude-swap's `toArgv` looks a first word up case-sensitively, so
    // `/profile List` is a switch to a profile called `List`.
    let switches = group.words().other_word_switches
        && !first.is_empty()
        && !group.words().subcommands.contains(&first);
    leads_with_any(group.words().idle_only, rest) || switches
}

/// Whether `rest` starts with all the words of one of `entries`.
/// Whether `rest` starts with one of `entries`, where `*` in an entry
/// stands for any one word.
fn leads_with_any(entries: &[&str], rest: &[&str]) -> bool {
    entries.iter().any(|entry| {
        let mut rest = rest.iter();
        entry.split(' ').all(|word| {
            rest.next()
                .is_some_and(|got| word == "*" || got.eq_ignore_ascii_case(word))
        })
    })
}

fn is_subcommand(group: Group, word: &str) -> bool {
    group
        .words()
        .subcommands
        .iter()
        .any(|known| known.eq_ignore_ascii_case(word))
}

fn filled(row: &Row, slot: &Slot, value: &str) -> Result<String> {
    match slot.kind {
        SlotKind::Choice(options) => options
            .iter()
            .find(|option| **option == value)
            .map(|option| (*option).to_owned())
            .ok_or(Error::NotAChoice { slot: slot.name }),
        SlotKind::Custom { max } => custom(slot.name, value, max),
        SlotKind::Number { min, max } => number(slot.name, value, min, max),
        SlotKind::ProfileName | SlotKind::Word => argument(row.group, slot.name, value),
        SlotKind::Prose { max } => {
            let subcommand = row.template.split(' ').nth(1).unwrap_or_default();
            let last = row.slots.last().is_some_and(|last| last.name == slot.name);
            if !last || !row.group.words().prose.contains(&subcommand) {
                return Err(Error::Template { row: row.id });
            }
            prose(slot.name, value, max)
        }
    }
}

/// Letters, digits, `.`, `_` and `-`, 1 to 64 of them.
pub(crate) fn is_word(value: &str) -> bool {
    (1..=64).contains(&value.len()) && value.bytes().all(is_word_byte)
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')
}

/// Rule 1: a word that can only ever be one argument.
fn argument(group: Group, slot: &'static str, value: &str) -> Result<String> {
    if !is_word(value) {
        return Err(Error::Word { slot });
    }
    if value.starts_with('-') {
        return Err(Error::LeadingDash { slot });
    }
    if is_subcommand(group, value) {
        return Err(Error::ReservedWord {
            slot,
            word: value.to_owned(),
        });
    }
    Ok(value.to_owned())
}

fn number(slot: &'static str, value: &str, min: u32, max: u32) -> Result<String> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Error::NotANumber { slot });
    }
    value
        .parse::<u32>()
        .ok()
        .filter(|number| (min..=max).contains(number))
        .map(|number| number.to_string())
        .ok_or(Error::NumberRange { slot, min, max })
}

/// Rule 2: one line, trimmed of spaces. Quotes would regroup tutien's
/// arguments; a backslash before Enter makes Claude insert a newline, and `@`
/// opens its file picker, which Enter would answer instead of submitting.
fn prose(slot: &'static str, value: &str, max: usize) -> Result<String> {
    let text = value.trim_matches(' ');
    if text.is_empty() {
        return Err(Error::Empty { slot });
    }
    let refused =
        |c: char| c.is_control() || matches!(c, '"' | '\\' | '@' | '\u{2028}' | '\u{2029}');
    if text.chars().any(refused) {
        return Err(Error::ProseCharacter { slot });
    }
    if text.chars().count() > max {
        return Err(Error::ProseLength { slot, max });
    }
    Ok(text.to_owned())
}

/// The Custom row: rule 1's word bans do not apply, since typing
/// `delete x` or `--project` is its purpose, but every word stays in the
/// ASCII set. JavaScript `\s` splits on U+FEFF and NBSP where Rust
/// `split_whitespace` does not, so a looser set could carry
/// `/profile<U+FEFF>api-key` past the excluded list.
fn custom(slot: &'static str, value: &str, max: usize) -> Result<String> {
    if value.len() > max {
        return Err(Error::CustomLength { max });
    }
    let words: Vec<&str> = value.split(' ').filter(|word| !word.is_empty()).collect();
    if words.is_empty() {
        return Err(Error::Empty { slot });
    }
    if let Some(word) = words.iter().find(|word| !word.bytes().all(is_word_byte)) {
        return Err(Error::CustomWord {
            word: (*word).to_owned(),
        });
    }
    Ok(words.join(" "))
}
