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

/// Whether `start` begins a block: its next line that is not blank is
/// indented deeper. As [`block_end`] would say, without walking the block,
/// so the gutter can ask it of every row it draws, every frame.
pub(crate) fn starts_block(buffer: &Buffer, start: usize) -> bool {
    let Some(base) = indent(buffer.line(start)) else {
        return false;
    };
    (start + 1..buffer.line_count().min(start + 1 + REACH))
        .find_map(|line| indent(buffer.line(line)))
        .is_some_and(|depth| depth > base)
}

/// The lines beginning the blocks that hold `line`, innermost first, in one
/// walk up the text: each is the nearest line above the last that is
/// indented less, as every line between them is deeper, so its block runs
/// on past `line`. A blank line belongs where the next line with text is.
pub(crate) fn holding(buffer: &Buffer, line: usize) -> Vec<usize> {
    let count = buffer.line_count();
    let Some(mut depth) = (line..count.min(line + REACH)).find_map(|at| indent(buffer.line(at)))
    else {
        return Vec::new();
    };
    let mut starts = Vec::new();
    for at in (line.saturating_sub(REACH)..line).rev() {
        if depth == 0 {
            break;
        }
        if let Some(found) = indent(buffer.line(at))
            && found < depth
        {
            starts.push(at);
            depth = found;
        }
    }
    starts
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
        if !starts_block(buffer, line) {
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
        let start = match starts_block(buffer, line) {
            true => Some(line),
            false => holding(buffer, line).first().copied(),
        };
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
