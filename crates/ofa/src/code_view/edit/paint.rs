//! Drawing the editor and taking the platform's text input. Only the rows
//! in view are shaped, each frame, from the buffer and its colours, so a
//! long file costs what one screen does. The same shaped rows answer
//! clicks and the input method's questions, so the caret, a click, and an
//! IME's candidate window never disagree about where a character is.
use super::{CodeEditor, State};
use crate::{
    actions, code_view::shown::Shown, fonts::StyledFont, input::ViewInputHandler,
    review::highlight::Span,
};
use gpui::{prelude::*, *};
use std::ops::Range;

/// Room between the line numbers and the text.
const GUTTER_PAD: f32 = 14.;
/// Room kept right of the caret when it scrolls into view.
const MARGIN: f32 = 24.;

/// A row as last shaped: which line, how it was drawn, and its layout.
struct Row {
    row: usize,
    shown: Shown,
    line: ShapedLine,
}

/// What the last frame drew, for clicks, the input method, and paging.
#[derive(Default)]
pub(crate) struct Painted {
    /// The text area, right of the gutter.
    pub(super) bounds: Option<Bounds<Pixels>>,
    pub(super) line_height: Pixels,
    /// Rows that fit in view, which Page Up and Down move by.
    pub(crate) rows: usize,
    shaped: Vec<Row>,
    /// Center the caret's row rather than only bring it into view.
    pub(crate) center: bool,
    /// The widest row shaped so far, which bounds sideways scrolling.
    widest: Pixels,
    /// Where the blame column ends, while one is drawn: a press left of it
    /// asks for that line's commit.
    pub(super) blame_right: Option<Pixels>,
    /// Where the inline blame was drawn, which hovers and clicks find.
    pub(super) inline_at: Option<Bounds<Pixels>>,
}

/// A token's colour, as the review draws it.
fn colour(theme: &crate::config::Theme, span: &Span) -> Hsla {
    crate::review::token_colour(theme, span.token).into()
}

impl CodeEditor {
    /// The source offset under `position`, from the rows last shaped, or
    /// from the row height and a typical character width elsewhere.
    fn offset_at(&self, position: Point<Pixels>) -> usize {
        let Some(bounds) = self.painted.bounds else {
            return self.buffer.cursor;
        };
        let height = self.painted.line_height.max(px(1.));
        let y = position.y - bounds.top() + self.scroll.y;
        let row = (y / height).floor().max(0.) as usize;
        let row = row.min(self.buffer.line_count() - 1);
        let start = self.buffer.line_range(row).start;
        let x = (position.x - bounds.left() + self.scroll.x).max(px(0.));
        match self.painted.shaped.iter().find(|shaped| shaped.row == row) {
            Some(shaped) => start + shaped.shown.source(shaped.line.closest_index_for_x(x)),
            None => {
                let column = (x / px(self.font.size * 0.6)).round() as usize;
                self.buffer.offset_at(row, column)
            }
        }
    }

    /// Where source `offset` is drawn, on the window, if its row is shaped.
    pub(super) fn point_of(&self, offset: usize) -> Option<Point<Pixels>> {
        let bounds = self.painted.bounds?;
        let row = self.buffer.row_of(offset);
        let shaped = self
            .painted
            .shaped
            .iter()
            .find(|shaped| shaped.row == row)?;
        let start = self.buffer.line_range(row).start;
        let x = shaped.line.x_for_index(shaped.shown.drawn(offset - start));
        Some(point(
            bounds.left() + x - self.scroll.x,
            bounds.top() + self.painted.line_height * row as f32 - self.scroll.y,
        ))
    }

    fn max_scroll(&self, bounds: Bounds<Pixels>) -> Point<Pixels> {
        let height = self.painted.line_height;
        let rows = self.buffer.line_count().saturating_sub(1) as f32;
        point(
            (self.painted.widest + px(MARGIN) - bounds.size.width).max(px(0.)),
            (height * rows).max(px(0.)),
        )
    }

    /// Scrolls so the caret's row and column are in view.
    fn reveal_caret(&mut self, bounds: Bounds<Pixels>, height: Pixels, caret_x: Option<Pixels>) {
        let row = self.buffer.row_of(self.buffer.cursor) as f32;
        let top = height * row;
        let view = bounds.size.height;
        if self.painted.center {
            self.scroll.y = (top - (view - height) / 2.).max(px(0.));
            self.painted.center = false;
        } else if top < self.scroll.y {
            self.scroll.y = top;
        } else if top + height > self.scroll.y + view {
            self.scroll.y = (top + height - view).max(px(0.));
        }
        if let Some(x) = caret_x {
            let width = bounds.size.width;
            if x < self.scroll.x {
                self.scroll.x = (x - px(MARGIN)).max(px(0.));
            } else if x + px(MARGIN) > self.scroll.x + width {
                self.scroll.x = x + px(MARGIN) - width;
            }
        }
    }

    /// The runs that draw `row`: its colours where known, the composing
    /// text underlined.
    fn runs(&self, row: usize, shown: &Shown, font: &Font, foreground: Hsla) -> Vec<TextRun> {
        let run = |len, color| TextRun {
            len,
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let range = self.buffer.line_range(row);
        let marked = self.buffer.marked.clone().and_then(|marked| {
            let start = marked.start.max(range.start);
            let end = marked.end.min(range.end);
            (start < end).then(|| shown.drawn_range(start - range.start..end - range.start))
        });
        let spans: Vec<(Range<usize>, Hsla)> = self
            .spans
            .get(row)
            .map(|spans| {
                spans
                    .iter()
                    .filter(|span| span.end <= range.len())
                    .map(|span| {
                        (
                            shown.drawn_range(span.start..span.end),
                            colour(&self.theme, span),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Each diagnostic's part of this row, as drawn, with its colour.
        let flagged: Vec<(Range<usize>, Hsla)> = self
            .diagnostics()
            .iter()
            .filter(|found| found.range.start <= range.end && found.range.end >= range.start)
            .map(|found| {
                let start = found.range.start.max(range.start) - range.start;
                let mut end = found.range.end.min(range.end) - range.start;
                // An empty range still marks the character it stands on.
                if end == start {
                    end = (start + 1).min(range.len());
                }
                (
                    shown.drawn_range(start..end),
                    self.severity_colour(found.severity),
                )
            })
            .filter(|(drawn, _)| !drawn.is_empty())
            .collect();
        let mut edges: Vec<usize> = spans
            .iter()
            .flat_map(|(range, _)| [range.start, range.end])
            .chain(marked.iter().flat_map(|range| [range.start, range.end]))
            .chain(
                flagged
                    .iter()
                    .flat_map(|(range, _)| [range.start, range.end]),
            )
            .chain([0, shown.text.len()])
            .filter(|edge| *edge <= shown.text.len() && shown.text.is_char_boundary(*edge))
            .collect();
        edges.sort_unstable();
        edges.dedup();
        edges
            .windows(2)
            .map(|pair| {
                let piece = pair[0]..pair[1];
                let color = spans
                    .iter()
                    .find(|(range, _)| range.start <= piece.start && piece.end <= range.end)
                    .map_or(foreground, |(_, color)| *color);
                let mut run = run(piece.len(), color);
                if marked
                    .as_ref()
                    .is_some_and(|marked| marked.start <= piece.start && piece.end <= marked.end)
                {
                    run.underline = Some(UnderlineStyle {
                        color: Some(color),
                        thickness: px(1.),
                        wavy: false,
                    });
                } else if let Some((_, colour)) = flagged
                    .iter()
                    .find(|(range, _)| range.start <= piece.start && piece.end <= range.end)
                {
                    run.underline = Some(UnderlineStyle {
                        color: Some(*colour),
                        thickness: px(1.),
                        wavy: true,
                    });
                }
                run
            })
            .filter(|run| run.len > 0)
            .collect()
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.close_completions();
        self.end_blame_hover(cx);
        cx.stop_propagation();
        if self.buffer.marked.is_some() || self.state != State::Ready {
            return;
        }
        if self
            .painted
            .inline_at
            .is_some_and(|bounds| bounds.contains(&event.position))
        {
            let row = self.buffer.row_of(self.buffer.cursor);
            self.open_blamed(row, cx);
            return;
        }
        if let (Some(right), Some(text)) = (self.painted.blame_right, self.painted.bounds)
            && event.position.x < right
        {
            let height = self.painted.line_height.max(px(1.));
            let row = ((event.position.y - text.top() + self.scroll.y) / height).floor();
            if row >= 0. {
                self.open_blamed(row as usize, cx);
            }
            return;
        }
        let offset = self.offset_at(event.position);
        match event.click_count {
            2 => self.buffer.select_word(offset),
            3.. => {
                let range = self.buffer.line_range(self.buffer.row_of(offset));
                let end = (range.end + 1).min(self.buffer.text().len());
                self.buffer.select_to(range.start, false);
                self.buffer.select_to(end, true);
            }
            _ => self.buffer.select_to(offset, event.modifiers.shift),
        }
        self.selecting = true;
        cx.notify();
    }

    fn scroll_wheel(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let Some(bounds) = self.painted.bounds else {
            return;
        };
        let delta = event.delta.pixel_delta(self.painted.line_height);
        let max = self.max_scroll(bounds);
        self.scroll.x = (self.scroll.x - delta.x).clamp(px(0.), max.x);
        self.scroll.y = (self.scroll.y - delta.y).clamp(px(0.), max.y);
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for CodeEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let painter = entity.clone();
        let theme = self.theme.clone();
        let base = div()
            .debug_selector(|| "code-editor".into())
            .size_full()
            .bg(rgb(theme.background))
            .text_color(rgb(theme.foreground))
            .text_font(&self.font)
            .text_size(px(self.font.size));
        match &self.state {
            State::Loading => {
                return base
                    .p_3()
                    .text_color(rgb(theme.muted))
                    .child(crate::i18n::tr("Reading file\u{2026}"))
                    .into_any_element();
            }
            State::Failed(error) => {
                return base
                    .debug_selector(|| "code-error".into())
                    .p_3()
                    .text_color(crate::menu::danger(&theme))
                    .child(error.clone())
                    .into_any_element();
            }
            State::Ready => {}
        }
        base.id("code-editor-body")
            .track_focus(&self.focus)
            // Blame's card goes with the pointer.
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered {
                    this.end_blame_hover(cx);
                }
            }))
            .flex()
            .flex_col()
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key_down))
            // The find bar's field handles these itself while it is focused.
            .on_action(cx.listener(|this, _: &actions::Cut, window, cx| {
                this.press_focused(super::keys::Key::Cut, window, cx);
            }))
            .on_action(cx.listener(|this, _: &actions::Copy, window, cx| {
                this.press_focused(super::keys::Key::Copy, window, cx);
            }))
            .on_action(cx.listener(|this, _: &actions::Paste, window, cx| {
                this.press_focused(super::keys::Key::Paste, window, cx);
            }))
            .on_action(cx.listener(|this, _: &actions::SelectAll, window, cx| {
                this.press_focused(super::keys::Key::SelectAll, window, cx);
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if !this.selecting {
                    this.hover_blame(event.position, cx);
                }
                if this.selecting && this.buffer.marked.is_none() {
                    let offset = this.offset_at(event.position);
                    this.buffer.select_to(offset, true);
                    this.reveal = true;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _, cx| {
                this.scroll_wheel(event, cx);
            }))
            .children(self.render_find(cx))
            .child(
                canvas(
                    move |bounds, window, cx| prepaint(&entity, bounds, window, cx),
                    move |bounds, gutter, window, cx| paint(&painter, bounds, gutter, window, cx),
                )
                .flex_1()
                .min_h_0()
                .w_full(),
            )
            .children(self.render_blame_hover())
            .children(self.render_blame())
            .children(self.render_diagnostic())
            .children(self.render_completions(cx))
            .into_any_element()
    }
}

/// The line numbers of the rows in view, shaped, and how wide they are,
/// with each blame annotation in view when blame shows.
struct Gutter {
    width: Pixels,
    numbers: Vec<(usize, ShapedLine)>,
    blame: Vec<(usize, ShapedLine)>,
    /// Inline blame, after the caret row's text when that row is in view.
    inline: Option<(usize, ShapedLine)>,
}

/// Lays out the rows in view: scrolls the caret in if asked, then shapes
/// each visible row and its number.
fn prepaint(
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
        let number_run = |len, color| TextRun {
            len,
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let sample_width = |chars: usize, window: &mut Window| {
            let sample: SharedString = "0".repeat(chars).into();
            window
                .text_system()
                .shape_line(
                    sample.clone(),
                    size,
                    &[number_run(sample.len(), muted)],
                    None,
                )
                .width
        };
        let blame_width = editor
            .gutter_blame()
            .is_some()
            .then(|| sample_width(super::annotate::WIDTH_CHARS, window) + px(GUTTER_PAD));
        let width = sample_width(digits.max(3), window)
            + px(GUTTER_PAD * 2.)
            + blame_width.unwrap_or_default();
        editor.painted.blame_right = blame_width.map(|blame| bounds.left() + blame);
        let text = Bounds::from_corners(
            point(bounds.left() + width, bounds.top()),
            bounds.bottom_right(),
        );
        editor.painted.line_height = height;
        editor.painted.rows = (text.size.height / height).floor().max(1.) as usize;
        let shape = |editor: &CodeEditor, row: usize, window: &mut Window| {
            let shown = Shown::new(editor.buffer.line(row));
            let runs = editor.runs(row, &shown, &font, foreground);
            let line =
                window
                    .text_system()
                    .shape_line(shown.text.clone().into(), size, &runs, None);
            Row { row, shown, line }
        };
        if std::mem::take(&mut editor.reveal) {
            let caret_row = editor.buffer.row_of(editor.buffer.cursor);
            let caret = shape(editor, caret_row, window);
            let start = editor.buffer.line_range(caret_row).start;
            let x = caret
                .line
                .x_for_index(caret.shown.drawn(editor.buffer.cursor - start));
            editor.reveal_caret(text, height, Some(x));
        }
        let max = editor.max_scroll(text);
        editor.scroll.y = editor.scroll.y.min(max.y.max(px(0.)));
        let first = (editor.scroll.y / height).floor().max(0.) as usize;
        let last = (first + editor.painted.rows + 1).min(editor.buffer.line_count());
        let caret_row = editor.buffer.row_of(editor.buffer.cursor);
        editor.painted.shaped = (first..last)
            .map(|row| shape(editor, row, window))
            .collect();
        editor.painted.widest = editor
            .painted
            .shaped
            .iter()
            .map(|row| row.line.width)
            .fold(editor.painted.widest, Pixels::max);
        editor.painted.bounds = Some(text);
        let numbers = (first..last)
            .map(|row| {
                let label: SharedString = (row + 1).to_string().into();
                let color = if row == caret_row { foreground } else { muted };
                let run = number_run(label.len(), color);
                (
                    row,
                    window.text_system().shape_line(label, size, &[run], None),
                )
            })
            .collect();
        let blame = match editor.gutter_blame() {
            Some(blame) => (first..last)
                .filter(|&row| blame.starts_run(row))
                .filter_map(|row| {
                    let label: SharedString = super::annotate::label(blame.line(row)?).into();
                    let run = number_run(label.len(), muted);
                    Some((
                        row,
                        window.text_system().shape_line(label, size, &[run], None),
                    ))
                })
                .collect(),
            None => Vec::new(),
        };
        let inline = editor
            .inline_blame()
            .filter(|_| (first..last).contains(&caret_row))
            .map(|label| {
                let label: SharedString = label.into();
                let run = TextRun {
                    font: Font {
                        style: FontStyle::Italic,
                        ..font.clone()
                    },
                    ..number_run(label.len(), muted.opacity(0.75))
                };
                (
                    caret_row,
                    window.text_system().shape_line(label, size, &[run], None),
                )
            });
        Gutter {
            width,
            numbers,
            blame,
            inline,
        }
    })
}

fn paint(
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
        let caret_row = editor.buffer.row_of(editor.buffer.cursor);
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
        });
        let mut inline_at = None;
        window.with_content_mask(Some(ContentMask { bounds: text }), |window| {
            let origin = text.left() - editor.scroll.x;
            for shaped in &editor.painted.shaped {
                let y = top(shaped.row);
                let range = editor.buffer.line_range(shaped.row);
                if shaped.row == caret_row && selection.is_empty() {
                    window.paint_quad(fill(
                        Bounds::new(point(text.left(), y), size(text.size.width, height)),
                        rgba((theme.active << 8) | 0x55),
                    ));
                }
                let start = selection.start.max(range.start);
                // A selected line break shows as a sliver past the text.
                let end = selection.end.min(range.end + 1);
                if start < end {
                    let x = |offset: usize| {
                        let offset = offset.min(range.end) - range.start;
                        shaped.line.x_for_index(shaped.shown.drawn(offset))
                    };
                    let extra = if end > range.end { px(6.) } else { px(0.) };
                    window.paint_quad(fill(
                        Bounds::from_corners(
                            point(origin + x(start), y),
                            point(origin + x(end) + extra, y + height),
                        ),
                        rgba((theme.palette[4] << 8) | 0x66),
                    ));
                }
                let _ =
                    shaped
                        .line
                        .paint(point(origin, y), height, TextAlign::Left, None, window, cx);
                if focused && shaped.row == caret_row {
                    let at = shaped.shown.drawn(editor.buffer.cursor - range.start);
                    let x = shaped.line.x_for_index(at);
                    let next = shaped.shown.text[at..]
                        .chars()
                        .next()
                        .map(|c| shaped.line.x_for_index(at + c.len_utf8()) - x);
                    let glyph = next.unwrap_or(px(editor.font.size * 0.55));
                    crate::caret::paint(window, &theme, point(origin + x, y), height, glyph);
                }
                if let Some((_, label)) =
                    gutter.inline.as_ref().filter(|(row, _)| *row == shaped.row)
                {
                    // Three spaces past the text, as GitLens leaves.
                    let gap = px(editor.font.size * 0.6 * 3.);
                    let at = point(origin + shaped.line.width + gap, y);
                    inline_at = Some(Bounds::new(at, size(label.width, height)));
                    let _ = label.paint(at, height, TextAlign::Left, None, window, cx);
                }
            }
        });
        editor.painted.inline_at = inline_at;
    });
}

impl EntityInputHandler for CodeEditor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.buffer.byte_range(range);
        *actual = Some(self.buffer.utf16(range.start)..self.buffer.utf16(range.end));
        Some(self.buffer.text()[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let selection = self.buffer.selection();
        Some(UTF16Selection {
            range: self.buffer.utf16(selection.start)..self.buffer.utf16(selection.end),
            reversed: self.buffer.cursor < self.buffer.anchor,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.buffer
            .marked
            .as_ref()
            .map(|marked| self.buffer.utf16(marked.start)..self.buffer.utf16(marked.end))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.buffer.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state != State::Ready {
            return;
        }
        self.buffer.compose(range, text, false, None);
        self.edited(cx);
        self.typed(text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state != State::Ready {
            return;
        }
        self.buffer.compose(range, text, true, selection);
        self.edited(cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.buffer.byte_range(range);
        let start = self.point_of(range.start)?;
        let end = self
            .point_of(range.end)
            .filter(|end| end.y == start.y)
            .unwrap_or(start);
        Some(Bounds::from_corners(
            start,
            point(end.x.max(start.x), start.y + self.painted.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.painted.bounds?;
        Some(self.buffer.utf16(self.offset_at(position)))
    }
}
