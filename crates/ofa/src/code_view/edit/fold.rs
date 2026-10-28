//! Folding: a line followed by more deeply indented ones starts a block,
//! which ends before the next line indented no deeper than it, blank
//! lines aside, as editors fold code they know nothing else about. A
//! folded block draws as its first line with a mark after it; a chevron in
//! the gutter, or Cmd-Alt-[ and ] (Ctrl-Shift-[ and ] elsewhere), folds
//! and unfolds it. Folds are lines of the text, dropped when an edit
//! leaves a line that no longer starts a block.
use crate::code_view::buffer::Buffer;
use std::collections::{BTreeSet, HashMap};

/// Lines a block is looked for in at most, past its start.
const REACH: usize = 20_000;

/// The width of `line`'s indentation, a tab counting as four, or `None`
/// for a blank line.
fn indent(line: &str) -> Option<usize> {
    if line.trim().is_empty() {
        return None;
    }
    Some(
        line.chars()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .map(|ch| if ch == '\t' { 4 } else { 1 })
            .sum(),
    )
}

/// The last line of the block `start` begins, if it begins one.
pub(crate) fn block_end(buffer: &Buffer, start: usize) -> Option<usize> {
    let base = indent(buffer.line(start))?;
    let count = buffer.line_count();
    let mut last = None;
    for line in start + 1..count.min(start + 1 + REACH) {
        match indent(buffer.line(line)) {
            None => continue,
            Some(depth) if depth > base => last = Some(line),
            Some(_) => break,
        }
    }
    last
}

#[derive(Debug, Default)]
pub(crate) struct Folds {
    folded: BTreeSet<usize>,
    /// Bumped by every change, so the rows know to be worked out again.
    generation: u64,
}

impl Folds {
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn is_folded(&self, line: usize) -> bool {
        self.folded.contains(&line)
    }

    /// Folds or unfolds the block `line` begins; whether it did either.
    pub(crate) fn toggle(&mut self, buffer: &Buffer, line: usize) -> bool {
        if self.folded.remove(&line) {
            self.generation += 1;
            return true;
        }
        if block_end(buffer, line).is_none() {
            return false;
        }
        self.folded.insert(line);
        self.generation += 1;
        true
    }

    /// Unfolds the block `line` begins, if it is folded; whether it was.
    pub(crate) fn toggle_if_folded(&mut self, line: usize) -> bool {
        let unfolded = self.folded.remove(&line);
        if unfolded {
            self.generation += 1;
        }
        unfolded
    }

    /// Folds the innermost block holding `line`, or the one it begins.
    pub(crate) fn fold_around(&mut self, buffer: &Buffer, line: usize) {
        let start = (0..=line)
            .rev()
            .take(REACH)
            .find(|&start| block_end(buffer, start).is_some_and(|end| end >= line));
        if let Some(start) = start
            && self.folded.insert(start)
        {
            self.generation += 1;
        }
    }

    /// Unfolds every block holding `line`, so it shows.
    pub(crate) fn unfold_around(&mut self, buffer: &Buffer, line: usize) -> bool {
        let holding: Vec<usize> = self
            .folded
            .range(..=line)
            .copied()
            .filter(|&start| {
                start == line || block_end(buffer, start).is_some_and(|end| end >= line)
            })
            .collect();
        for start in &holding {
            self.folded.remove(start);
        }
        if !holding.is_empty() {
            self.generation += 1;
        }
        !holding.is_empty()
    }

    /// Each folded block's first line and last, leaving out folds that no
    /// longer begin a block.
    pub(crate) fn hidden(&self, buffer: &Buffer) -> HashMap<usize, usize> {
        self.folded
            .iter()
            .filter_map(|&start| Some((start, block_end(buffer, start)?)))
            .collect()
    }

    /// Whether `line` is inside a folded block, so the caret may not stay
    /// there.
    pub(crate) fn hides(&self, buffer: &Buffer, line: usize) -> bool {
        self.folded
            .range(..line)
            .any(|&start| block_end(buffer, start).is_some_and(|end| end >= line))
    }
}

#[cfg(test)]
mod tests;
