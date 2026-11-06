//! A code tab's text while it is edited: the file's characters exactly as
//! read, a caret and a selection in byte offsets, the IME's marked text, and
//! the undo history. Pure and synchronous, so every edit is tested without a
//! window; the view only draws what it holds and passes keys in.
//!
//! The text keeps `\n` line breaks. A file read with `\r\n` keeps that
//! ending in [`Buffer::ending`] and is written back with it, so saving never
//! rewrites every line of a Windows checkout.
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

mod carets;
mod lines;
mod pairs;

/// Edits undone at most; the oldest is forgotten first.
const MAX_UNDO: usize = 200;

/// The line break a file was read with, and is written back with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Ending {
    #[default]
    Lf,
    CrLf,
}

impl Ending {
    fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

/// How a new indentation level is typed: the file's own habit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Indent {
    Tab,
    Spaces(usize),
}

impl Indent {
    /// A tab when more indented lines start with one than with a space,
    /// else four spaces.
    fn of(text: &str) -> Self {
        let (tabs, spaces) =
            text.lines().fold((0usize, 0usize), |(tabs, spaces), line| {
                match line.as_bytes().first() {
                    Some(b'\t') => (tabs + 1, spaces),
                    Some(b' ') => (tabs, spaces + 1),
                    _ => (tabs, spaces),
                }
            });
        if tabs > spaces {
            Self::Tab
        } else {
            Self::Spaces(4)
        }
    }

    fn text(self) -> String {
        match self {
            Self::Tab => "\t".to_owned(),
            Self::Spaces(count) => " ".repeat(count),
        }
    }
}

/// What an edit was, so typing a word undoes as one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Typing,
    Deleting,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    text: String,
    cursor: usize,
    anchor: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Buffer {
    text: String,
    /// Byte offset of each line's first character.
    starts: Vec<usize>,
    pub(crate) cursor: usize,
    pub(crate) anchor: usize,
    /// The IME's text being composed, which the next commit replaces.
    pub(crate) marked: Option<Range<usize>>,
    /// The character column up/down movement keeps, across short lines.
    goal: Option<usize>,
    pub(crate) ending: Ending,
    indent: Indent,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last: Option<Kind>,
    /// Bumped by every change, so the view knows when to colour again.
    pub(crate) revision: u64,
    /// The text last read from or written to the file, so undoing back to
    /// it leaves nothing unsaved.
    saved: String,
    /// Carets besides the first, as `(anchor, cursor)`.
    carets: Vec<(usize, usize)>,
    /// While an edit runs at every caret: whether its undo step is taken.
    batch: Option<bool>,
}

impl Buffer {
    /// The buffer for a file's text as read.
    pub(crate) fn new(raw: &str) -> Self {
        // CRLF only when every break is one: a file mixing both keeps its
        // text as read, so Save does not rewrite its LF lines as CRLF.
        let breaks = raw.matches('\n').count();
        let ending = if breaks > 0 && raw.matches("\r\n").count() == breaks {
            Ending::CrLf
        } else {
            Ending::Lf
        };
        let text = match ending {
            Ending::CrLf => raw.replace("\r\n", "\n"),
            Ending::Lf => raw.to_owned(),
        };
        let indent = Indent::of(&text);
        let mut buffer = Self {
            saved: text.clone(),
            text,
            starts: Vec::new(),
            cursor: 0,
            anchor: 0,
            marked: None,
            goal: None,
            ending,
            indent,
            undo: Vec::new(),
            redo: Vec::new(),
            last: None,
            revision: 0,
            carets: Vec::new(),
            batch: None,
        };
        buffer.index();
        buffer
    }

    fn index(&mut self) {
        self.starts.clear();
        self.starts.push(0);
        self.starts
            .extend(self.text.match_indices('\n').map(|(offset, _)| offset + 1));
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// The text as the file holds it, with its own line breaks.
    pub(crate) fn contents(&self) -> String {
        match self.ending {
            Ending::Lf => self.text.clone(),
            Ending::CrLf => self.text.replace('\n', Ending::CrLf.as_str()),
        }
    }

    pub(crate) fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// The byte range of line `row`, without its line break.
    pub(crate) fn line_range(&self, row: usize) -> Range<usize> {
        let start = self.starts.get(row).copied().unwrap_or(self.text.len());
        let end = self
            .starts
            .get(row + 1)
            .map_or(self.text.len(), |next| next - 1);
        start..end.max(start)
    }

    pub(crate) fn line(&self, row: usize) -> &str {
        &self.text[self.line_range(row)]
    }

    /// The line holding byte `offset`.
    pub(crate) fn row_of(&self, offset: usize) -> usize {
        self.starts
            .partition_point(|start| *start <= offset)
            .saturating_sub(1)
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.text != self.saved
    }

    /// `text`, as this buffer held it, is now what the file holds. Typing
    /// done while it was written stays unsaved.
    pub(crate) fn mark_saved(&mut self, text: String) {
        self.saved = text;
    }

    pub(crate) fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    pub(crate) fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    /// Moves the caret to `offset`, rounded down to a character boundary,
    /// keeping the anchor when `extend`.
    pub(crate) fn select_to(&mut self, offset: usize, extend: bool) {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        self.cursor = offset;
        if !extend {
            self.anchor = offset;
        }
        self.goal = None;
        self.last = None;
    }

    pub(crate) fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.text.len();
        self.goal = None;
    }

    /// Selects the word, or the run of other characters, around `offset`.
    pub(crate) fn select_word(&mut self, offset: usize) {
        let row = self.row_of(offset);
        let range = self.line_range(row);
        let line = &self.text[range.clone()];
        let at = offset.saturating_sub(range.start);
        if let Some((start, word)) = line
            .split_word_bound_indices()
            .find(|(start, word)| *start <= at && at < start + word.len())
        {
            self.anchor = range.start + start;
            self.cursor = range.start + start + word.len();
        } else {
            self.select_to(offset, false);
        }
        self.goal = None;
    }

    /// The previous grapheme boundary, so a letter and its combining marks,
    /// such as a decomposed Vietnamese "ế", move and delete as one.
    fn previous(&self, offset: usize) -> usize {
        self.text[..offset]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    fn next(&self, offset: usize) -> usize {
        self.text[offset..]
            .graphemes(true)
            .next()
            .map_or(offset, |grapheme| offset + grapheme.len())
    }

    fn previous_word(&self, offset: usize) -> usize {
        self.text[..offset]
            .split_word_bound_indices()
            .rev()
            .find(|(_, word)| !word.trim().is_empty())
            .map_or(0, |(index, _)| index)
    }

    fn next_word(&self, offset: usize) -> usize {
        self.text[offset..]
            .split_word_bound_indices()
            .find(|(_, word)| !word.trim().is_empty())
            .map_or(self.text.len(), |(index, word)| offset + index + word.len())
    }

    /// The character column of `offset` within its line.
    fn column(&self, offset: usize) -> usize {
        let start = self.line_range(self.row_of(offset)).start;
        self.text[start..offset].chars().count()
    }

    /// The offset of character `column` of line `row`, or its end.
    pub(crate) fn offset_at(&self, row: usize, column: usize) -> usize {
        let range = self.line_range(row.min(self.line_count() - 1));
        self.text[range.clone()]
            .char_indices()
            .nth(column)
            .map_or(range.end, |(index, _)| range.start + index)
    }

    pub(crate) fn move_left(&mut self, extend: bool, word: bool) {
        let selection = self.selection();
        let to = if !extend && !selection.is_empty() {
            selection.start
        } else if word {
            self.previous_word(self.cursor)
        } else {
            self.previous(self.cursor)
        };
        self.select_to(to, extend);
    }

    pub(crate) fn move_right(&mut self, extend: bool, word: bool) {
        let selection = self.selection();
        let to = if !extend && !selection.is_empty() {
            selection.end
        } else if word {
            self.next_word(self.cursor)
        } else {
            self.next(self.cursor)
        };
        self.select_to(to, extend);
    }

    /// Moves `rows` lines down (up when negative), keeping the column the
    /// caret started from.
    pub(crate) fn move_rows(&mut self, rows: isize, extend: bool) {
        let goal = self.goal.unwrap_or_else(|| self.column(self.cursor));
        let row = self.row_of(self.cursor);
        let last = self.line_count() - 1;
        // Past the first or last line is that line's far end, as in every
        // editor.
        let to = match row.checked_add_signed(rows) {
            None => 0,
            Some(target) if target > last => self.text.len(),
            Some(target) => self.offset_at(target, goal),
        };
        self.select_to(to, extend);
        self.goal = Some(goal);
    }

    /// Home goes to the line's first non-blank character, or to its very
    /// start when already there.
    pub(crate) fn move_home(&mut self, extend: bool) {
        let range = self.line_range(self.row_of(self.cursor));
        let line = &self.text[range.clone()];
        let first = range.start + (line.len() - line.trim_start().len());
        let to = if self.cursor == first {
            range.start
        } else {
            first
        };
        self.select_to(to, extend);
    }

    pub(crate) fn move_end(&mut self, extend: bool) {
        let end = self.line_range(self.row_of(self.cursor)).end;
        self.select_to(end, extend);
    }

    pub(crate) fn move_to_start(&mut self, extend: bool) {
        self.select_to(0, extend);
    }

    pub(crate) fn move_to_end(&mut self, extend: bool) {
        self.select_to(self.text.len(), extend);
    }

    fn remember(&mut self, kind: Kind) {
        // An edit at every caret is one step, taken before the first.
        match self.batch {
            Some(true) => return,
            Some(false) => self.batch = Some(true),
            None => {}
        }
        let joins = self.last == Some(kind) && kind != Kind::Other;
        if !joins {
            self.undo.push(Snapshot {
                text: self.text.clone(),
                cursor: self.cursor,
                anchor: self.anchor,
            });
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last = Some(kind);
    }

    /// Replaces `range` with `text` and puts the caret after it. The whole
    /// change is one step of the history unless it continues the last one.
    fn splice(&mut self, range: Range<usize>, text: &str, kind: Kind) {
        if range.is_empty() && text.is_empty() {
            return;
        }
        self.remember(kind);
        self.text.replace_range(range.clone(), text);
        self.cursor = range.start + text.len();
        self.anchor = self.cursor;
        self.marked = None;
        self.goal = None;
        self.revision += 1;
        self.index();
    }

    /// Types `text` over the selection. A line break is followed by the
    /// current line's indentation.
    pub(crate) fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let kind = if text.contains('\n') {
            Kind::Other
        } else {
            Kind::Typing
        };
        self.splice(self.selection(), &text, kind);
    }

    /// A line break, keeping the line's indentation.
    pub(crate) fn newline(&mut self) {
        let line = self.line(self.row_of(self.selection().start));
        let indent: String = line
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        self.splice(self.selection(), &format!("\n{indent}"), Kind::Other);
    }

    /// Tab: one indentation level at the caret, or before each selected line.
    pub(crate) fn indent(&mut self) {
        let selection = self.selection();
        let level = self.indent.text();
        if self.row_of(selection.start) == self.row_of(selection.end) {
            self.splice(selection, &level, Kind::Other);
            return;
        }
        self.reindent(selection, |line| format!("{level}{line}"));
    }

    /// Shift-Tab: one indentation level less before each selected line.
    pub(crate) fn outdent(&mut self) {
        let width = match self.indent {
            Indent::Tab => 1,
            Indent::Spaces(count) => count,
        };
        self.reindent(self.selection(), |line| {
            let blank = line
                .chars()
                .take(width)
                .take_while(|c| *c == ' ' || *c == '\t')
                .count();
            match line.strip_prefix('\t') {
                Some(rest) => rest.to_owned(),
                None => line[blank..].to_owned(),
            }
        });
    }

    fn reindent(&mut self, selection: Range<usize>, change: impl Fn(&str) -> String) {
        let first = self.row_of(selection.start);
        let last = self.row_of(selection.end);
        let start = self.line_range(first).start;
        let end = self.line_range(last).end;
        let changed: Vec<String> = (first..=last).map(|row| change(self.line(row))).collect();
        let changed = changed.join("\n");
        if changed == self.text[start..end] {
            return;
        }
        self.splice(start..end, &changed, Kind::Other);
        self.anchor = start;
        self.cursor = start + changed.len();
    }

    /// Backspace: the selection, else the character before the caret, else
    /// the word before it with `word`.
    pub(crate) fn delete_backward(&mut self, word: bool) {
        let selection = self.selection();
        let range = if !selection.is_empty() {
            selection
        } else if word {
            self.previous_word(self.cursor)..self.cursor
        } else {
            self.previous(self.cursor)..self.cursor
        };
        self.splice(range, "", Kind::Deleting);
    }

    pub(crate) fn delete_forward(&mut self, word: bool) {
        let selection = self.selection();
        let range = if !selection.is_empty() {
            selection
        } else if word {
            self.cursor..self.next_word(self.cursor)
        } else {
            self.cursor..self.next(self.cursor)
        };
        self.splice(range, "", Kind::Deleting);
    }

    /// Deletes from the caret to the start of its line, as Cmd-Backspace.
    pub(crate) fn delete_to_line_start(&mut self) {
        let start = self.line_range(self.row_of(self.cursor)).start;
        let range = if self.selection().is_empty() {
            start..self.cursor
        } else {
            self.selection()
        };
        self.splice(range, "", Kind::Other);
    }

    /// Removes the selection and returns it, for Cut.
    pub(crate) fn cut(&mut self) -> Option<String> {
        let selection = self.selection();
        if selection.is_empty() {
            return None;
        }
        let cut = self.text[selection.clone()].to_owned();
        self.splice(selection, "", Kind::Other);
        Some(cut)
    }

    /// The IME's text: `range` (UTF-16, of the whole text) or the marked
    /// text or the selection is replaced, and stays marked while composing.
    pub(crate) fn compose(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        composing: bool,
        selection: Option<Range<usize>>,
    ) {
        let range = range
            .map(|range| self.byte_range(range))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection());
        let inserted = text.replace("\r\n", "\n").replace('\r', "\n");
        // Each composing step joins the last typing step, so undo removes
        // the committed word, not each keystroke the IME showed.
        self.splice(range.clone(), &inserted, Kind::Typing);
        if composing && !inserted.is_empty() {
            self.marked = Some(range.start..range.start + inserted.len());
            if let Some(selection) = selection {
                let within = |units| range.start + from_utf16(&inserted, units);
                self.anchor = within(selection.start);
                self.cursor = within(selection.end);
            }
        }
    }

    pub(crate) fn undo(&mut self) -> bool {
        self.step(true)
    }

    pub(crate) fn redo(&mut self) -> bool {
        self.step(false)
    }

    fn step(&mut self, back: bool) -> bool {
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some(snapshot) = from.pop() else {
            return false;
        };
        to.push(Snapshot {
            text: std::mem::replace(&mut self.text, snapshot.text),
            cursor: self.cursor,
            anchor: self.anchor,
        });
        self.cursor = snapshot.cursor.min(self.text.len());
        self.anchor = snapshot.anchor.min(self.text.len());
        self.marked = None;
        self.goal = None;
        self.last = None;
        self.carets.clear();
        self.revision += 1;
        self.index();
        true
    }

    /// Takes the text read from the file again, keeping the caret's line
    /// and column where they still exist. The history is dropped: its
    /// snapshots are of other text.
    pub(crate) fn reload(&mut self, raw: &str) {
        let row = self.row_of(self.cursor);
        let column = self.column(self.cursor);
        let revision = self.revision + 1;
        *self = Self::new(raw);
        self.revision = revision;
        let offset = self.offset_at(row, column);
        self.select_to(offset, false);
    }

    /// `range` in UTF-16 units of the whole text, as bytes, clamped and
    /// rounded forward off split surrogate pairs.
    pub(crate) fn byte_range(&self, range: Range<usize>) -> Range<usize> {
        let start = from_utf16(&self.text, range.start.min(range.end));
        let end = from_utf16(&self.text, range.start.max(range.end));
        start..end
    }

    pub(crate) fn utf16(&self, offset: usize) -> usize {
        to_utf16(&self.text, offset)
    }
}

pub(crate) fn from_utf16(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (byte, ch) in text.char_indices() {
        if units >= offset {
            return byte;
        }
        units += ch.len_utf16();
    }
    text.len()
}

pub(crate) fn to_utf16(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].encode_utf16().count()
}

#[cfg(test)]
mod tests;
