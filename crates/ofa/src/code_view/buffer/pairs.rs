//! Brackets and quotes as editors type them: an opening one brings its
//! closing one, which typing it again steps over; a selection typed over
//! with one is wrapped instead; and Backspace between an empty pair takes
//! both. The bracket matching the one at the caret is found for drawing.
use super::{Buffer, Kind};
use std::ops::Range;

/// Characters a bracket's match is looked for in, either way.
const MATCH_REACH: usize = 200_000;

/// The closing character of an opening one that is typed in pairs.
fn closing(open: char) -> Option<char> {
    Some(match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '"' => '"',
        '\'' => '\'',
        '`' => '`',
        _ => return None,
    })
}

fn is_quote(ch: char) -> bool {
    matches!(ch, '"' | '\'' | '`')
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

impl Buffer {
    fn char_before(&self, offset: usize) -> Option<char> {
        self.text[..offset].chars().next_back()
    }

    fn char_after(&self, offset: usize) -> Option<char> {
        self.text[offset..].chars().next()
    }

    /// Types `text`, one character a key gives, with the pairs editors
    /// keep: whether it did more than insert it.
    pub(crate) fn type_paired(&mut self, text: &str) -> bool {
        let mut chars = text.chars();
        let (Some(ch), None) = (chars.next(), chars.next()) else {
            return false;
        };
        let selection = self.selection();
        // Typing a closing character before the same one steps over it.
        if selection.is_empty()
            && matches!(ch, ')' | ']' | '}' | '"' | '\'' | '`')
            && self.char_after(self.cursor) == Some(ch)
        {
            self.select_to(self.cursor + ch.len_utf8(), false);
            self.last = Some(Kind::Typing);
            return true;
        }
        let Some(close) = closing(ch) else {
            return false;
        };
        if !selection.is_empty() {
            let wrapped = format!("{ch}{}{close}", &self.text[selection.clone()]);
            self.splice(selection.clone(), &wrapped, Kind::Other);
            // The text stays selected inside its new pair.
            self.anchor = selection.start + ch.len_utf8();
            self.cursor = self.anchor + selection.len();
            return true;
        }
        let before = self.char_before(self.cursor);
        let after = self.char_after(self.cursor);
        // A quote after a letter is an apostrophe or a lifetime, and a pair
        // is only opened where nothing would be swallowed by it.
        let opens_here = after.is_none_or(|next| next.is_whitespace() || ")]},;:".contains(next));
        if !opens_here || (is_quote(ch) && before.is_some_and(is_word)) {
            return false;
        }
        let at = self.cursor;
        self.splice(at..at, &format!("{ch}{close}"), Kind::Typing);
        self.select_to(at + ch.len_utf8(), false);
        self.last = Some(Kind::Typing);
        true
    }

    /// Backspace between an empty pair takes both: whether it did.
    pub(crate) fn delete_pair(&mut self) -> bool {
        if !self.selection().is_empty() {
            return false;
        }
        let (Some(open), Some(next)) =
            (self.char_before(self.cursor), self.char_after(self.cursor))
        else {
            return false;
        };
        if closing(open) != Some(next) {
            return false;
        }
        let range = self.cursor - open.len_utf8()..self.cursor + next.len_utf8();
        self.splice(range, "", Kind::Deleting);
        true
    }

    /// The bracket next to the caret and the one matching it, as byte
    /// ranges, when both are found.
    pub(crate) fn matching_brackets(&self) -> Option<(Range<usize>, Range<usize>)> {
        let cursor = self.cursor;
        let near = [
            self.char_after(cursor).map(|ch| (cursor, ch)),
            self.char_before(cursor)
                .map(|ch| (cursor - ch.len_utf8(), ch)),
        ];
        near.into_iter().flatten().find_map(|(at, ch)| {
            let found = self.match_of(at, ch)?;
            Some((at..at + 1, found..found + 1))
        })
    }

    /// Where the bracket matching `ch`, at `at`, is.
    fn match_of(&self, at: usize, ch: char) -> Option<usize> {
        let (open, close, forward) = match ch {
            '(' => ('(', ')', true),
            '[' => ('[', ']', true),
            '{' => ('{', '}', true),
            ')' => ('(', ')', false),
            ']' => ('[', ']', false),
            '}' => ('{', '}', false),
            _ => return None,
        };
        let mut depth = 0usize;
        if forward {
            for (index, found) in self.text[at..].char_indices().take(MATCH_REACH) {
                if found == open {
                    depth += 1;
                } else if found == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some(at + index);
                    }
                }
            }
        } else {
            for (index, found) in self.text[..=at].char_indices().rev().take(MATCH_REACH) {
                if found == close {
                    depth += 1;
                } else if found == open {
                    depth -= 1;
                    if depth == 0 {
                        return Some(index);
                    }
                }
            }
        }
        None
    }
}
