//! More than one caret: Alt-click or the add-caret keys put another caret
//! in the text, and Cmd-D or Ctrl-D selects the next match of the selected
//! word with one more. Typing, deleting and moving then act at every
//! caret, as one step of the undo history; anything else leaves only the
//! first. Each caret keeps its own selection, as `(anchor, cursor)`.
use super::Buffer;
use std::cmp::Reverse;

/// Carets kept at most, besides the first.
const MAX_CARETS: usize = 1_000;

impl Buffer {
    /// Whether there are carets besides the first.
    pub(crate) fn has_carets(&self) -> bool {
        !self.carets.is_empty()
    }

    /// The other carets' selections, as byte ranges, and their carets.
    pub(crate) fn other_carets(
        &self,
    ) -> impl Iterator<Item = (std::ops::Range<usize>, usize)> + '_ {
        self.carets
            .iter()
            .map(|&(anchor, cursor)| (anchor.min(cursor)..anchor.max(cursor), cursor))
    }

    /// Leaves only the first caret.
    pub(crate) fn clear_carets(&mut self) {
        self.carets.clear();
    }

    /// Every caret, the first one first.
    fn all_carets(&self) -> Vec<(usize, usize)> {
        std::iter::once((self.anchor, self.cursor))
            .chain(self.carets.iter().copied())
            .collect()
    }

    /// Takes `all` as the carets, the first one first, dropping any that
    /// came to share a place with another.
    fn set_carets(&mut self, mut all: Vec<(usize, usize)>) {
        let len = self.text.len();
        for caret in &mut all {
            caret.0 = caret.0.min(len);
            caret.1 = caret.1.min(len);
        }
        let (anchor, cursor) = all[0];
        self.anchor = anchor;
        self.cursor = cursor;
        let mut seen = vec![cursor];
        self.carets = all
            .into_iter()
            .skip(1)
            .filter(|caret| {
                let fresh = !seen.contains(&caret.1);
                seen.push(caret.1);
                fresh
            })
            .take(MAX_CARETS)
            .collect();
    }

    /// Adds a caret at `offset`, which becomes the first; one already there
    /// is taken away instead, as editors toggle them.
    pub(crate) fn add_caret(&mut self, offset: usize) {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        let mut all = self.all_carets();
        if let Some(at) = all.iter().position(|caret| caret.1 == offset) {
            if all.len() > 1 {
                all.remove(at);
                self.set_carets(all);
            }
            return;
        }
        all.insert(0, (offset, offset));
        self.set_carets(all);
        self.goal = None;
    }

    /// A caret on the line above or below the first, at its column.
    pub(crate) fn add_caret_vertically(&mut self, down: bool) {
        let all = self.all_carets();
        let edge = match down {
            true => all.iter().map(|caret| caret.1).max(),
            false => all.iter().map(|caret| caret.1).min(),
        };
        let Some(edge) = edge else {
            return;
        };
        let row = self.row_of(edge);
        let target = match down {
            true if row + 1 < self.line_count() => row + 1,
            false if row > 0 => row - 1,
            _ => return,
        };
        let column = self.text[self.line_range(row).start..edge].chars().count();
        let offset = self.offset_at(target, column);
        let mut all = all;
        all.insert(0, (offset, offset));
        self.set_carets(all);
    }

    /// Cmd-D or Ctrl-D: selects the word at the caret, or, with text
    /// selected, the next place it occurs with one more caret.
    pub(crate) fn add_next_match(&mut self) {
        let selection = self.selection();
        if selection.is_empty() {
            self.select_word(self.cursor);
            return;
        }
        let needle = self.text[selection].to_owned();
        let all = self.all_carets();
        let from = all
            .iter()
            .map(|&(anchor, cursor)| anchor.max(cursor))
            .max()
            .unwrap_or(0);
        let taken = |start: usize| {
            all.iter()
                .any(|&(anchor, cursor)| anchor.min(cursor) == start)
        };
        let found = self.text[from..]
            .match_indices(&needle)
            .map(|(at, _)| from + at)
            .chain(self.text[..from].match_indices(&needle).map(|(at, _)| at))
            .find(|&start| !taken(start));
        let Some(start) = found else {
            return;
        };
        let mut all = all;
        all.insert(0, (start, start + needle.len()));
        self.set_carets(all);
    }

    /// Runs `edit` at every caret as if it were the only one, last in the
    /// text first, so each leaves the places before it as they were; the
    /// whole run is one step of the undo history.
    pub(crate) fn at_each_caret(&mut self, mut edit: impl FnMut(&mut Self)) {
        if self.carets.is_empty() {
            edit(self);
            return;
        }
        let mut all = self.all_carets();
        let mut order: Vec<usize> = (0..all.len()).collect();
        order.sort_by_key(|&index| Reverse(all[index].0.min(all[index].1)));
        self.batch = Some(false);
        for index in order {
            let (anchor, cursor) = all[index];
            let start = anchor.min(cursor);
            let before = self.text.len();
            self.anchor = anchor;
            self.cursor = cursor;
            edit(self);
            let grown = self.text.len() as isize - before as isize;
            all[index] = (self.anchor, self.cursor);
            for (other, caret) in all.iter_mut().enumerate() {
                if other != index && caret.0.min(caret.1) > start {
                    let shift = |at: usize| at.saturating_add_signed(grown);
                    *caret = (shift(caret.0), shift(caret.1));
                }
            }
        }
        self.batch = None;
        self.set_carets(all);
    }

    /// Every caret's selected text, joined by line breaks, for Copy.
    pub(crate) fn selected_everywhere(&self) -> String {
        let mut ranges: Vec<std::ops::Range<usize>> = self
            .all_carets()
            .into_iter()
            .map(|(anchor, cursor)| anchor.min(cursor)..anchor.max(cursor))
            .filter(|range| !range.is_empty())
            .collect();
        ranges.sort_by_key(|range| range.start);
        ranges
            .into_iter()
            .map(|range| &self.text[range])
            .collect::<Vec<_>>()
            .join("\n")
    }
}
