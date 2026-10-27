//! Commands on whole lines, as editors bind them: comment, move, copy and
//! delete the lines the selection touches, and find text.
//! Each change is one step of the undo history.
use super::{Buffer, Kind};
use std::ops::Range;

impl Buffer {
    /// The first and last rows the selection touches. A selection that ends
    /// at the very start of a line leaves that line out, as a selection
    /// made by dragging down whole lines does.
    fn touched_rows(&self) -> (usize, usize) {
        let selection = self.selection();
        let first = self.row_of(selection.start);
        let mut last = self.row_of(selection.end);
        if last > first && self.line_range(last).start == selection.end {
            last -= 1;
        }
        (first, last)
    }

    /// The bytes of rows `first..=last`, without the last one's line break.
    fn rows_range(&self, first: usize, last: usize) -> Range<usize> {
        self.line_range(first).start..self.line_range(last).end
    }

    /// Replaces `range`, whole rows, with `text` and selects `selected`, a
    /// range of the new text, as the lines it shows now.
    fn replace_rows(&mut self, range: Range<usize>, text: &str, selected: Range<usize>) {
        self.splice(range, text, Kind::Other);
        self.anchor = selected.start;
        self.cursor = selected.end;
    }

    /// Comments the touched lines out with `prefix`, or back in when every
    /// line holding text already starts with it. The prefix goes at the
    /// shallowest line's indentation, so the block keeps its shape.
    pub(crate) fn toggle_comment(&mut self, prefix: &str) {
        let (first, last) = self.touched_rows();
        let rows: Vec<&str> = (first..=last).map(|row| self.line(row)).collect();
        let indent = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
        let filled: Vec<&&str> = rows.iter().filter(|line| !line.trim().is_empty()).collect();
        if filled.is_empty() {
            return;
        }
        let commented = filled
            .iter()
            .all(|line| line.trim_start_matches([' ', '\t']).starts_with(prefix));
        let column = filled.iter().map(|line| indent(line)).min().unwrap_or(0);
        let changed: Vec<String> = rows
            .iter()
            .map(|line| {
                if line.trim().is_empty() {
                    return (*line).to_owned();
                }
                if commented {
                    let at = indent(line);
                    let rest = &line[at + prefix.len()..];
                    let rest = rest.strip_prefix(' ').unwrap_or(rest);
                    format!("{}{rest}", &line[..at])
                } else {
                    format!("{}{prefix} {}", &line[..column], &line[column..])
                }
            })
            .collect();
        let text = changed.join("\n");
        let range = self.rows_range(first, last);
        let start = range.start;
        self.replace_rows(range, &text, start..start + text.len());
    }

    /// Moves the touched lines one line up, or down, past their neighbour.
    /// Whether they moved: the first line cannot go up, nor the last down.
    pub(crate) fn move_lines(&mut self, up: bool) -> bool {
        let (first, last) = self.touched_rows();
        let (from, to) = match up {
            true if first > 0 => (first - 1, last),
            false if last + 1 < self.line_count() => (first, last + 1),
            _ => return false,
        };
        let block = self.text[self.rows_range(first, last)].to_owned();
        let neighbour = match up {
            true => self.line(from).to_owned(),
            false => self.line(to).to_owned(),
        };
        let range = self.rows_range(from, to);
        let start = range.start;
        let (text, selected) = match up {
            true => (format!("{block}\n{neighbour}"), start..start + block.len()),
            false => {
                let at = start + neighbour.len() + 1;
                (format!("{neighbour}\n{block}"), at..at + block.len())
            }
        };
        self.replace_rows(range, &text, selected);
        true
    }

    /// Copies the touched lines below themselves and selects the copy.
    pub(crate) fn duplicate_lines(&mut self) {
        let (first, last) = self.touched_rows();
        let range = self.rows_range(first, last);
        let block = self.text[range.clone()].to_owned();
        let at = range.end + 1;
        let text = format!("{block}\n{block}");
        self.replace_rows(range, &text, at..at + block.len());
    }

    /// Deletes the touched lines, line breaks and all, leaving the caret at
    /// the start of the line that follows them.
    pub(crate) fn delete_lines(&mut self) {
        let (first, last) = self.touched_rows();
        let start = self.line_range(first).start;
        let end = match self.starts.get(last + 1) {
            Some(next) => *next,
            // The last line has no break after it, so the one before goes.
            None => {
                let end = self.text.len();
                let start = start.saturating_sub(1);
                self.splice(start..end, "", Kind::Other);
                let row = self.row_of(self.cursor);
                let line_start = self.line_range(row).start;
                self.select_to(line_start, false);
                return;
            }
        };
        self.splice(start..end, "", Kind::Other);
    }

    /// Every place `query` occurs, ignoring ASCII case, at most `limit`.
    pub(crate) fn find_all(&self, query: &str, limit: usize) -> Vec<Range<usize>> {
        if query.is_empty() {
            return Vec::new();
        }
        let (text, query) = (self.text.as_bytes(), query.as_bytes());
        let mut found = Vec::new();
        let mut at = 0;
        while at + query.len() <= text.len() && found.len() < limit {
            if text[at..at + query.len()].eq_ignore_ascii_case(query)
                && self.text.is_char_boundary(at)
                && self.text.is_char_boundary(at + query.len())
            {
                found.push(at..at + query.len());
                at += query.len();
            } else {
                at += 1;
            }
        }
        found
    }

    /// Selects `range`, a match found in this text.
    pub(crate) fn select_range(&mut self, range: Range<usize>) {
        self.select_to(range.start, false);
        self.select_to(range.end, true);
    }
}

impl Buffer {
    /// Replaces `range` with `text`, as one step, leaving the caret after
    /// it: a completion taken.
    pub(crate) fn replace(&mut self, range: Range<usize>, text: &str) {
        let end = range.end.min(self.text.len());
        let start = range.start.min(end);
        if !self.text.is_char_boundary(start) || !self.text.is_char_boundary(end) {
            return;
        }
        self.splice(start..end, text, Kind::Other);
    }

    /// Applies `edits`, last first, as one step of the history, keeping
    /// the caret where it was as far as the new text allows: a file
    /// formatted. Edits that do not fit the text are skipped. Whether the
    /// text changed.
    pub(crate) fn apply_edits(&mut self, edits: &[(Range<usize>, String)]) -> bool {
        let mut text = self.text.clone();
        let mut last = usize::MAX;
        for (range, new) in edits {
            let fits = range.end <= last
                && range.end <= text.len()
                && text.is_char_boundary(range.start)
                && text.is_char_boundary(range.end);
            if fits {
                text.replace_range(range.clone(), new);
                last = range.start;
            }
        }
        if text == self.text {
            return false;
        }
        let cursor = self.cursor;
        let end = self.text.len();
        self.splice(0..end, &text, Kind::Other);
        self.select_to(cursor, false);
        true
    }
}

impl Buffer {
    /// The indentation a new level takes: its width, and whether it is
    /// spaces rather than a tab.
    pub(crate) fn indent_style(&self) -> (usize, bool) {
        match self.indent {
            super::Indent::Tab => (4, false),
            super::Indent::Spaces(count) => (count, true),
        }
    }
}
