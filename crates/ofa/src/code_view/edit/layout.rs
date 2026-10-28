//! The rows the editor draws, which need not be the file's lines: a folded
//! block shows as its first line, and with word wrap a long line takes as
//! many rows as it needs. Rows are worked out again only when the text,
//! the folds or the wrap width change, never per frame. Code fonts are
//! monospaced, so a row's width in characters is known without shaping.
use super::fold::Folds;
use crate::code_view::{buffer::Buffer, shown::Shown};
use std::ops::Range;

/// One drawn row: its line, and the part of the line it draws, as bytes of
/// the line as shown; `None` for the whole line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) line: usize,
    pub(crate) part: Option<Range<usize>>,
    /// The line's last row, where its end and a fold's mark are drawn.
    pub(crate) last: bool,
}

/// What the rows were worked out for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    revision: u64,
    folds: u64,
    columns: Option<usize>,
}

#[derive(Debug, Default)]
pub(crate) struct Layout {
    rows: Vec<Row>,
    /// Each line's first row; a hidden line has its fold's row.
    first: Vec<u32>,
    key: Option<Key>,
}

/// Where `text`, a line as shown, breaks to fit `columns` characters a
/// row: after the last space that fits, else at the width.
pub(crate) fn wrap(text: &str, columns: usize) -> Vec<Range<usize>> {
    let columns = columns.max(8);
    let mut parts = Vec::new();
    let mut start = 0;
    while text[start..].chars().count() > columns {
        let mut fits = start;
        let mut space = None;
        for (count, (at, ch)) in text[start..].char_indices().enumerate() {
            if count == columns {
                break;
            }
            fits = start + at + ch.len_utf8();
            if ch == ' ' && count > 0 {
                space = Some(fits);
            }
        }
        let end = space.filter(|&space| space > start).unwrap_or(fits);
        parts.push(start..end);
        start = end;
    }
    parts.push(start..text.len());
    parts
}

impl Layout {
    /// Works the rows out again unless the text, the folds and the width
    /// are as they were.
    pub(crate) fn update(&mut self, buffer: &Buffer, folds: &Folds, columns: Option<usize>) {
        let key = Key {
            revision: buffer.revision,
            folds: folds.generation(),
            columns,
        };
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        self.rows.clear();
        self.first.clear();
        let hidden = folds.hidden(buffer);
        let mut line = 0;
        let count = buffer.line_count();
        while line < count {
            let row = u32::try_from(self.rows.len()).unwrap_or(u32::MAX);
            self.first.push(row);
            match columns {
                Some(columns) if buffer.line(line).len() > columns => {
                    let shown = Shown::new(buffer.line(line));
                    let parts = wrap(&shown.text, columns);
                    let last = parts.len() - 1;
                    self.rows
                        .extend(parts.into_iter().enumerate().map(|(index, part)| Row {
                            line,
                            part: Some(part),
                            last: index == last,
                        }));
                }
                _ => self.rows.push(Row {
                    line,
                    part: None,
                    last: true,
                }),
            }
            // The lines a fold hides draw nothing, and find its row.
            if let Some(end) = hidden.get(&line) {
                for _ in line + 1..=*end {
                    self.first.push(row);
                }
                line = end + 1;
            } else {
                line += 1;
            }
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.rows.len().max(1)
    }

    pub(crate) fn row(&self, index: usize) -> Option<&Row> {
        self.rows.get(index)
    }

    /// The first row of `line`.
    pub(crate) fn first_row(&self, line: usize) -> usize {
        self.first.get(line).map_or(line, |row| *row as usize)
    }

    /// The row drawing `drawn`, a byte of `line` as shown.
    pub(crate) fn row_of(&self, line: usize, drawn: usize) -> usize {
        let first = self.first_row(line);
        let mut index = first;
        while let Some(row) = self.rows.get(index + 1)
            && row.line == line
            && row.part.as_ref().is_some_and(|part| part.start <= drawn)
        {
            index += 1;
        }
        index
    }
}

#[cfg(test)]
mod tests;
