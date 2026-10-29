//! Laying out and painting the rows in view. Rows come from the editor's
//! [`Layout`](super::layout::Layout): a folded block is one row, and with
//! word wrap a long line is several, each shaped from its part of the line.
//! The gutter numbers each line's first row, shows a chevron on a line that
//! starts a block, and the blame when it is on; the text area draws the
//! current line, every caret's selection, the bracket at the caret and its
//! match, indent guides, the carets, and inline blame.
use super::{
    CodeEditor,
    paint::{GUTTER_PAD, MARGIN, Row},
};
use crate::{
    code_view::{changes::Mark, shown::Shown},
    input::ViewInputHandler,
};
use gpui::*;
use std::ops::Range;

/// What a folded line shows after its text.
const FOLDED_MARK: &str = " \u{22ef} ";

/// The gutter's shaped labels, by the row they go on, and how wide it is.
pub(super) struct Gutter {
    width: Pixels,
    numbers: Vec<(usize, ShapedLine)>,
    /// A chevron on each row that starts a block: open or folded.
    chevrons: Vec<(usize, ShapedLine)>,
    blame: Vec<(usize, ShapedLine)>,
    /// Inline blame, after the caret line's last row when it is in view.
    inline: Option<(usize, ShapedLine)>,
    /// The mark after each folded line's last row.
    folded: Vec<(usize, ShapedLine)>,
    /// Each row's change since the last commit.
    marks: Vec<(usize, Mark)>,
    /// Where the change marks are drawn, across.
    marks_x: Pixels,
    /// Rows with a breakpoint, and the row the debugger stopped on.
    breakpoints: Vec<usize>,
    stopped: Option<usize>,
}

/// The runs of `runs`, which draw a whole line, that draw `part` of it.
fn slice_runs(runs: &[TextRun], part: &Range<usize>) -> Vec<TextRun> {
    let mut at = 0;
    let mut sliced = Vec::new();
    for run in runs {
        let (start, end) = (at, at + run.len);
        at = end;
        let (from, to) = (start.max(part.start), end.min(part.end));
        if from < to {
            sliced.push(TextRun {
                len: to - from,
                ..run.clone()
            });
        }
    }
    sliced
}

/// Lays out the rows in view: scrolls the caret in if asked, then shapes
/// each visible row and its gutter.
pub(super) fn prepaint(
    entity: &Entity<CodeEditor>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Gutter {
    entity.update(cx, |editor, _| {
        let font = window.text_style().font();
        let size = px(editor.font.size);
        let height = px(editor.font.line_height());
        let theme = editor.theme.clone();
        let foreground: Hsla = rgb(theme.foreground).into();
        let muted: Hsla = rgb(theme.muted).into();
        let digits = editor.buffer.line_count().max(1).ilog10() as usize + 1;
        let plain_run = |len, color| TextRun {
            len,
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shape_label = |text: SharedString, color: Hsla, window: &mut Window| {
            let run = plain_run(text.len(), color);
            window.text_system().shape_line(text, size, &[run], None)
        };
        let sample_width = |chars: usize, window: &mut Window| {
            shape_label("0".repeat(chars).into(), muted, window).width
        };
        let blame_width = editor
            .gutter_blame()
            .is_some()
            .then(|| sample_width(super::annotate::WIDTH_CHARS, window) + px(GUTTER_PAD));
        let width = sample_width(digits.max(3), window)
            + px(GUTTER_PAD * 2.)
            + blame_width.unwrap_or_default();
        editor.painted.blame_right = blame_width.map(|blame| bounds.left() + blame);
        let marks_x = bounds.left() + blame_width.unwrap_or_default();
        editor.painted.change_zone = Some(marks_x..marks_x + px(GUTTER_PAD / 2. + 2.));
        editor.painted.number_zone =
            Some(marks_x + px(GUTTER_PAD / 2. + 2.)..bounds.left() + width - px(GUTTER_PAD));
        editor.painted.fold_zone =
            Some(bounds.left() + width - px(GUTTER_PAD)..bounds.left() + width);
        let text = Bounds::from_corners(
            point(bounds.left() + width, bounds.top()),
            bounds.bottom_right(),
        );
        editor.painted.line_height = height;
        editor.painted.rows = (text.size.height / height).floor().max(1.) as usize;
        // The caret never stays in a folded block.
        let caret_line = editor.buffer.row_of(editor.buffer.cursor);
        if editor.folds.hides(&editor.buffer, caret_line) {
            editor.folds.unfold_around(&editor.buffer, caret_line);
        }
        let columns = editor.wrap.then(|| {
            let character = sample_width(1, window).max(px(1.));
            ((text.size.width - px(MARGIN)) / character).floor().max(8.) as usize
        });
        editor.layout.update(&editor.buffer, &editor.folds, columns);
        let shape = |editor: &CodeEditor, index: usize, window: &mut Window| -> Option<Row> {
            let row = editor.layout.row(index)?.clone();
            let shown = Shown::new(editor.buffer.line(row.line));
            let runs = editor.runs(row.line, &shown, &font, foreground);
            let part = row.part.clone().unwrap_or(0..shown.text.len());
            let runs = slice_runs(&runs, &part);
            let line = window.text_system().shape_line(
                shown.text[part.clone()].to_owned().into(),
                size,
                &runs,
                None,
            );
            Some(Row {
                row: index,
                line_number: row.line,
                part,
                last: row.last,
                shown,
                line,
            })
        };
        if std::mem::take(&mut editor.reveal) {
            let start = editor.buffer.line_range(caret_line).start;
            let drawn =
                Shown::new(editor.buffer.line(caret_line)).drawn(editor.buffer.cursor - start);
            let index = editor.layout.row_of(caret_line, drawn);
            let x = shape(editor, index, window).map(|caret| {
                caret
                    .line
                    .x_for_index(drawn.saturating_sub(caret.part.start))
            });
            editor.reveal_caret(text, height, index, x);
        }
        let max = editor.max_scroll(text);
        editor.scroll.y = editor.scroll.y.min(max.y.max(px(0.)));
        let first = (editor.scroll.y / height).floor().max(0.) as usize;
        let last = (first + editor.painted.rows + 1).min(editor.layout.len());
        editor.painted.shaped = (first..last)
            .filter_map(|index| shape(editor, index, window))
            .collect();
        editor.painted.widest = editor
            .painted
            .shaped
            .iter()
            .map(|row| row.line.width)
            .fold(editor.painted.widest, Pixels::max);
        editor.painted.bounds = Some(text);
        // Labels go on each line's first row.
        let starts: Vec<(usize, usize)> = editor
            .painted
            .shaped
            .iter()
            .filter(|row| row.part.start == 0)
            .map(|row| (row.row, row.line_number))
            .collect();
        let numbers = starts
            .iter()
            .map(|&(index, line)| {
                let color = if line == caret_line {
                    foreground
                } else {
                    muted
                };
                (
                    index,
                    shape_label((line + 1).to_string().into(), color, window),
                )
            })
            .collect();
        let chevrons = starts
            .iter()
            .filter(|&&(_, line)| super::fold::starts_block(&editor.buffer, line))
            .map(|&(index, line)| {
                let mark = match editor.folds.is_folded(line) {
                    true => "\u{25b8}",
                    false => "\u{25be}",
                };
                (index, shape_label(mark.into(), muted.opacity(0.7), window))
            })
            .collect();
        let folded = editor
            .painted
            .shaped
            .iter()
            .filter(|row| row.last && editor.folds.is_folded(row.line_number))
            .map(|row| (row.row, shape_label(FOLDED_MARK.into(), muted, window)))
            .collect();
        let blame = match editor.gutter_blame() {
            Some(blame) => starts
                .iter()
                .filter(|&&(_, line)| blame.starts_run(line))
                .filter_map(|&(index, line)| {
                    let label = super::annotate::label(blame.line(line)?);
                    Some((index, shape_label(label.into(), muted, window)))
                })
                .collect(),
            None => Vec::new(),
        };
        let inline_row = editor
            .painted
            .shaped
            .iter()
            .find(|row| row.line_number == caret_line && row.last)
            .map(|row| row.row);
        let inline = inline_row.zip(editor.inline_blame()).map(|(index, label)| {
            let label: SharedString = label.into();
            let run = TextRun {
                font: Font {
                    style: FontStyle::Italic,
                    ..font.clone()
                },
                ..plain_run(label.len(), muted.opacity(0.75))
            };
            (
                index,
                window.text_system().shape_line(label, size, &[run], None),
            )
        });
        let marks = starts
            .iter()
            .filter_map(|&(index, line)| Some((index, editor.change_mark(line)?)))
            .collect();
        let breakpoints = starts
            .iter()
            .filter(|&&(_, line)| {
                u32::try_from(line + 1).is_ok_and(|line| editor.breakpoints.contains(&line))
            })
            .map(|&(index, _)| index)
            .collect();
        let stopped = editor.exec_line.and_then(|line| {
            let line = line.checked_sub(1)? as usize;
            starts
                .iter()
                .find(|&&(_, at)| at == line)
                .map(|&(index, _)| index)
        });
        Gutter {
            width,
            numbers,
            chevrons,
            blame,
            inline,
            folded,
            marks,
            marks_x,
            breakpoints,
            stopped,
        }
    })
}

pub(super) fn paint(
    entity: &Entity<CodeEditor>,
    bounds: Bounds<Pixels>,
    gutter: Gutter,
    window: &mut Window,
    cx: &mut App,
) {
    entity.update(cx, |editor, cx| {
        let Some(text) = editor.painted.bounds else {
            return;
        };
        let height = editor.painted.line_height;
        let focused = editor.focus.is_focused(window);
        window.handle_input(&editor.focus, ViewInputHandler::new(text, cx.entity()), cx);
        let top = |row: usize| bounds.top() + height * row as f32 - editor.scroll.y;
        let theme = editor.theme.clone();
        let selection = editor.buffer.selection();
        let caret_line = editor.buffer.row_of(editor.buffer.cursor);
        // Every caret's selection and caret, the first one's first.
        let selections: Vec<(Range<usize>, usize)> =
            std::iter::once((selection.clone(), editor.buffer.cursor))
                .chain(editor.buffer.other_carets())
                .collect();
        let (revision, cursor) = (editor.buffer.revision, editor.buffer.cursor);
        let known = editor
            .painted
            .brackets
            .as_ref()
            .is_some_and(|known| known.revision == revision && known.cursor == cursor);
        if !known {
            editor.painted.brackets = Some(super::paint::Brackets {
                revision,
                cursor,
                found: editor.buffer.matching_brackets(),
            });
        }
        let brackets = editor
            .painted
            .brackets
            .as_ref()
            .and_then(|known| known.found.clone());
        let (indent_width, _) = editor.buffer.indent_style();
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for (row, label) in &gutter.blame {
                let x = bounds.left() + px(GUTTER_PAD / 2.);
                let _ = label.paint(
                    point(x, top(*row)),
                    height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            for (row, number) in &gutter.numbers {
                let x = bounds.left() + gutter.width - px(GUTTER_PAD) - number.width;
                let _ = number.paint(
                    point(x, top(*row)),
                    height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            for row in &gutter.breakpoints {
                let dot = height * 0.5;
                let at = point(
                    gutter.marks_x + px(GUTTER_PAD / 2. + 3.),
                    top(*row) + (height - dot) / 2.,
                );
                window.paint_quad(
                    fill(
                        Bounds::new(at, size(dot, dot)),
                        rgb(theme.ink(theme.palette[1])),
                    )
                    .corner_radii(dot / 2.),
                );
            }
            for (row, mark) in &gutter.marks {
                let (colour, bar) = match mark {
                    Mark::Added => (
                        theme.palette[2],
                        Bounds::new(
                            point(gutter.marks_x + px(2.), top(*row)),
                            size(px(3.), height),
                        ),
                    ),
                    Mark::Modified => (
                        theme.palette[4],
                        Bounds::new(
                            point(gutter.marks_x + px(2.), top(*row)),
                            size(px(3.), height),
                        ),
                    ),
                    // A short wedge where lines were deleted above this one.
                    Mark::Deleted => (
                        theme.palette[1],
                        Bounds::new(
                            point(gutter.marks_x + px(1.), top(*row) - px(2.)),
                            size(px(6.), px(4.)),
                        ),
                    ),
                };
                window.paint_quad(fill(bar, rgb(theme.ink(colour))));
            }
            for (row, chevron) in &gutter.chevrons {
                let x = bounds.left() + gutter.width - px(GUTTER_PAD) + px(2.);
                let _ = chevron.paint(
                    point(x, top(*row)),
                    height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
        });
        let mut inline_at = None;
        // Blank lines keep the guides of the line before them.
        let mut guides = 0usize;
        window.with_content_mask(Some(ContentMask { bounds: text }), |window| {
            let origin = text.left() - editor.scroll.x;
            for shaped in &editor.painted.shaped {
                let y = top(shaped.row);
                let range = editor.buffer.line_range(shaped.line_number);
                let part = shaped.part.clone();
                if gutter.stopped == Some(shaped.row) {
                    window.paint_quad(fill(
                        Bounds::new(point(text.left(), y), size(text.size.width, height)),
                        rgba((theme.palette[3] << 8) | 0x40),
                    ));
                }
                if shaped.line_number == caret_line && selection.is_empty() {
                    window.paint_quad(fill(
                        Bounds::new(point(text.left(), y), size(text.size.width, height)),
                        rgba((theme.active << 8) | 0x55),
                    ));
                }
                // A source offset of the line, as drawn on this row.
                let drawn = |offset: usize| {
                    shaped
                        .shown
                        .drawn(offset.clamp(range.start, range.end) - range.start)
                };
                let x = |drawn: usize| {
                    shaped
                        .line
                        .x_for_index(drawn.clamp(part.start, part.end) - part.start)
                };
                if part.start == 0 {
                    let text = &shaped.shown.text;
                    let lead = text.len() - text.trim_start_matches(' ').len();
                    if lead < text.len() {
                        guides = lead / indent_width.max(1);
                    }
                    for level in 0..guides.min(40) {
                        let at = origin + x(level * indent_width.max(1));
                        window.paint_quad(fill(
                            Bounds::new(point(at, y), size(px(1.), height)),
                            rgba((theme.active << 8) | 0xcc),
                        ));
                    }
                }
                for (selected, _) in &selections {
                    let (start, end) = (drawn(selected.start), drawn(selected.end));
                    // A selected line break shows as a sliver past the text.
                    let breaks =
                        shaped.last && selected.end > range.end && selected.start <= range.end;
                    let (from, to) = (start.max(part.start), end.min(part.end));
                    if from < to || (breaks && from <= to) {
                        let extra = if breaks { px(6.) } else { px(0.) };
                        window.paint_quad(fill(
                            Bounds::from_corners(
                                point(origin + x(from), y),
                                point(origin + x(to) + extra, y + height),
                            ),
                            rgba((theme.palette[4] << 8) | 0x66),
                        ));
                    }
                }
                // The bracket at the caret and its match, boxed.
                for bracket in brackets.iter().flat_map(|(near, far)| [near, far]) {
                    let at = drawn(bracket.start);
                    if range.start <= bracket.start
                        && bracket.end <= range.end
                        && part.start <= at
                        && at < part.end
                    {
                        window.paint_quad(
                            outline(
                                Bounds::from_corners(
                                    point(origin + x(at), y + px(1.)),
                                    point(origin + x(drawn(bracket.end)), y + height - px(1.)),
                                ),
                                rgb(theme.muted),
                                BorderStyle::Solid,
                            )
                            .background(rgba((theme.active << 8) | 0x99)),
                        );
                    }
                }
                let _ =
                    shaped
                        .line
                        .paint(point(origin, y), height, TextAlign::Left, None, window, cx);
                // A caret at a wrap draws at the start of the next row.
                let here = |offset: usize| {
                    let at = drawn(offset);
                    (range.start <= offset && offset <= range.end)
                        && part.start <= at
                        && (at < part.end || (at == part.end && shaped.last))
                };
                for (_, other) in selections.iter().skip(1) {
                    if focused && here(*other) {
                        let glyph = px(editor.font.size * 0.55);
                        crate::caret::paint(
                            window,
                            &theme,
                            point(origin + x(drawn(*other)), y),
                            height,
                            glyph,
                        );
                    }
                }
                let cursor = editor.buffer.cursor;
                if focused && here(cursor) {
                    let at = drawn(cursor);
                    let next = shaped.shown.text[at..]
                        .chars()
                        .next()
                        .filter(|_| at < part.end)
                        .map(|c| x(at + c.len_utf8()) - x(at));
                    let glyph = next.unwrap_or(px(editor.font.size * 0.55));
                    crate::caret::paint(window, &theme, point(origin + x(at), y), height, glyph);
                }
                let mut end = origin + shaped.line.width;
                if let Some((_, mark)) = gutter.folded.iter().find(|(row, _)| *row == shaped.row) {
                    let _ = mark.paint(point(end, y), height, TextAlign::Left, None, window, cx);
                    end += mark.width;
                }
                if let Some((_, label)) =
                    gutter.inline.as_ref().filter(|(row, _)| *row == shaped.row)
                {
                    // Three spaces past the text, as GitLens leaves.
                    let gap = px(editor.font.size * 0.6 * 3.);
                    let at = point(end + gap, y);
                    inline_at = Some(Bounds::new(at, size(label.width, height)));
                    let _ = label.paint(at, height, TextAlign::Left, None, window, cx);
                }
            }
        });
        editor.painted.inline_at = inline_at;
    });
}
