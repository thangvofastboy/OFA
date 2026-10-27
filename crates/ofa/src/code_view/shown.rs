//! A line as the editor draws it. The file's text is untrusted and kept
//! exactly, but a tab draws as spaces to the next stop and a control or
//! direction-override character as a visible dot, so what is drawn is
//! never reordered or hidden. Each source character boundary maps to its
//! drawn one, both ways, for the caret, selections, clicks, and the IME.
use crate::notifications::unsafe_char;
use std::ops::Range;

/// Columns between tab stops.
const TAB: usize = 4;
/// What an unsafe character draws as.
const DOT: char = '\u{b7}';

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) text: String,
    /// `(source byte, drawn byte)` at each character boundary, both rising.
    edges: Vec<(usize, usize)>,
}

impl Shown {
    pub(crate) fn new(line: &str) -> Self {
        let mut text = String::with_capacity(line.len());
        let mut edges = Vec::with_capacity(line.len() + 1);
        let mut column = 0;
        for (index, c) in line.char_indices() {
            edges.push((index, text.len()));
            if c == '\t' {
                let width = TAB - column % TAB;
                text.extend(std::iter::repeat_n(' ', width));
                column += width;
            } else if unsafe_char(c) {
                text.push(DOT);
                column += 1;
            } else {
                text.push(c);
                column += 1;
            }
        }
        edges.push((line.len(), text.len()));
        Self { text, edges }
    }

    /// Where source byte `offset` of the line draws.
    pub(crate) fn drawn(&self, offset: usize) -> usize {
        let index = self.edges.partition_point(|(source, _)| *source <= offset);
        self.edges
            .get(index.saturating_sub(1))
            .map_or(0, |(_, drawn)| *drawn)
    }

    /// The source byte drawn at `offset`, rounded to the nearer edge of a
    /// tab's spaces.
    pub(crate) fn source(&self, offset: usize) -> usize {
        let index = self.edges.partition_point(|(_, drawn)| *drawn <= offset);
        let Some(&(source, drawn)) = self.edges.get(index.saturating_sub(1)) else {
            return 0;
        };
        match self.edges.get(index) {
            Some(&(next, next_drawn)) if offset - drawn > next_drawn - offset => next,
            _ => source,
        }
    }

    /// `range` of the source line, as drawn.
    pub(crate) fn drawn_range(&self, range: Range<usize>) -> Range<usize> {
        self.drawn(range.start)..self.drawn(range.end)
    }
}

#[cfg(test)]
mod tests;
