//! Drawing the editor and taking the platform's text input. Only the rows
//! in view are shaped, each frame, from the buffer and its colours, so a
//! long file costs what one screen does. The same shaped rows answer
//! clicks and the input method's questions, so the caret, a click, and an
//! IME's candidate window never disagree about where a character is.
use super::{CodeEditor, State};
use crate::{actions, code_view::shown::Shown, fonts::StyledFont, review::highlight::Span};
use gpui::{prelude::*, *};
use std::ops::Range;

/// Room between the line numbers and the text.
pub(super) const GUTTER_PAD: f32 = 14.;
/// Room kept right of the caret when it scrolls into view.
pub(super) const MARGIN: f32 = 24.;

/// A row as last shaped: which row and line, the part of the line it draws
/// (bytes of the line as shown), and its layout.
pub(super) struct Row {
    pub(super) row: usize,
    pub(super) line_number: usize,
    pub(super) part: Range<usize>,
    /// The line's last row.
    pub(super) last: bool,
    pub(super) shown: Shown,
    pub(super) line: ShapedLine,
}

/// What the last frame drew, for clicks, the input method, and paging.
#[derive(Default)]
pub(crate) struct Painted {
    /// The text area, right of the gutter.
    pub(super) bounds: Option<Bounds<Pixels>>,
    pub(super) line_height: Pixels,
    /// Rows that fit in view, which Page Up and Down move by.
    pub(crate) rows: usize,
    pub(super) shaped: Vec<Row>,
    /// Center the caret's row rather than only bring it into view.
    pub(crate) center: bool,
    /// The widest row shaped so far, which bounds sideways scrolling.
    pub(super) widest: Pixels,
    /// The gutter's strip of fold chevrons, across.
    pub(super) fold_zone: Option<Range<Pixels>>,
    /// The gutter's strip of change marks, across.
    pub(super) change_zone: Option<Range<Pixels>>,
    /// The line numbers, across, where a click sets a breakpoint.
    pub(super) number_zone: Option<Range<Pixels>>,
    /// Where the blame column ends, while one is drawn: a press left of it
    /// asks for that line's commit.
    pub(super) blame_right: Option<Pixels>,
    /// Where the inline blame was drawn, which hovers and clicks find.
    pub(super) inline_at: Option<Bounds<Pixels>>,
    /// The brackets matched at a revision and caret, kept while neither
    /// moves: finding a match can walk far through the text.
    pub(super) brackets: Option<Brackets>,
}

/// The text's revision and caret, and the brackets matched there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Brackets {
    pub(super) revision: u64,
    pub(super) cursor: usize,
    pub(super) found: Option<(Range<usize>, Range<usize>)>,
}

/// A token's colour, as the review draws it.
fn colour(theme: &crate::config::Theme, span: &Span) -> Hsla {
    crate::review::token_colour(theme, span.token).into()
}

impl CodeEditor {
    /// The source offset under `position`, from the rows last shaped, or
    /// from the row height and a typical character width elsewhere.
    pub(super) fn offset_at(&self, position: Point<Pixels>) -> usize {
        let Some(bounds) = self.painted.bounds else {
            return self.buffer.cursor;
        };
        let index = self.row_at(position.y);
        let x = (position.x - bounds.left() + self.scroll.x).max(px(0.));
        match self
            .painted
            .shaped
            .iter()
            .find(|shaped| shaped.row == index)
        {
            Some(shaped) => {
                let start = self.buffer.line_range(shaped.line_number).start;
                let drawn = shaped.part.start + shaped.line.closest_index_for_x(x);
                start + shaped.shown.source(drawn)
            }
            None => {
                let line = self.layout.row(index).map_or(0, |row| row.line);
                let column = (x / px(self.font.size * 0.6)).round() as usize;
                self.buffer.offset_at(line, column)
            }
        }
    }

    /// The drawn row at height `y` on the window.
    pub(super) fn row_at(&self, y: Pixels) -> usize {
        let Some(bounds) = self.painted.bounds else {
            return 0;
        };
        let height = self.painted.line_height.max(px(1.));
        let row = ((y - bounds.top() + self.scroll.y) / height)
            .floor()
            .max(0.) as usize;
        row.min(self.layout.len() - 1)
    }

    /// Where source `offset` is drawn, on the window, if its row is shaped.
    pub(super) fn point_of(&self, offset: usize) -> Option<Point<Pixels>> {
        let bounds = self.painted.bounds?;
        let line = self.buffer.row_of(offset);
        let start = self.buffer.line_range(line).start;
        let shaped = self.painted.shaped.iter().find(|shaped| {
            let drawn = shaped.shown.drawn(offset - start);
            shaped.line_number == line
                && shaped.part.start <= drawn
                && (drawn < shaped.part.end || shaped.last)
        })?;
        let drawn = shaped.shown.drawn(offset - start) - shaped.part.start;
        let x = shaped.line.x_for_index(drawn);
        Some(point(
            bounds.left() + x - self.scroll.x,
            bounds.top() + self.painted.line_height * shaped.row as f32 - self.scroll.y,
        ))
    }

    pub(super) fn max_scroll(&self, bounds: Bounds<Pixels>) -> Point<Pixels> {
        let height = self.painted.line_height;
        let rows = self.layout.len().saturating_sub(1) as f32;
        point(
            (self.painted.widest + px(MARGIN) - bounds.size.width).max(px(0.)),
            (height * rows).max(px(0.)),
        )
    }

    /// Scrolls so the caret's row and column are in view.
    pub(super) fn reveal_caret(
        &mut self,
        bounds: Bounds<Pixels>,
        height: Pixels,
        row: usize,
        caret_x: Option<Pixels>,
    ) {
        let row = row as f32;
        // Wrapped rows fit the width, so only an unwrapped one scrolls sideways.
        let caret_x = caret_x.filter(|_| !self.wrap);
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
    pub(super) fn runs(
        &self,
        row: usize,
        shown: &Shown,
        font: &Font,
        foreground: Hsla,
    ) -> Vec<TextRun> {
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
        if let Some(zone) = &self.painted.change_zone
            && zone.contains(&event.position.x)
        {
            let line = self
                .layout
                .row(self.row_at(event.position.y))
                .map(|row| row.line);
            if let Some(line) = line.filter(|&line| self.change_mark(line).is_some()) {
                self.open_hunk(line, event.position, cx);
                return;
            }
        }
        if let Some(zone) = &self.painted.number_zone
            && zone.contains(&event.position.x)
        {
            let line = self
                .layout
                .row(self.row_at(event.position.y))
                .map(|row| row.line);
            if let Some(line) = line.and_then(|line| u32::try_from(line + 1).ok()) {
                cx.emit(crate::code_view::navigate::WindowAsk::Breakpoint(line));
            }
            return;
        }
        if let Some(zone) = &self.painted.fold_zone
            && zone.contains(&event.position.x)
        {
            let line = self
                .layout
                .row(self.row_at(event.position.y))
                .map(|row| row.line);
            if let Some(line) = line
                && self.folds.toggle(&self.buffer, line)
            {
                cx.notify();
            }
            return;
        }
        if let Some(right) = self.painted.blame_right
            && event.position.x < right
        {
            let line = self
                .layout
                .row(self.row_at(event.position.y))
                .map(|row| row.line);
            if let Some(line) = line {
                self.open_blamed(line, cx);
            }
            return;
        }
        let offset = self.offset_at(event.position);
        // Alt-click puts another caret there, or takes one away.
        if event.modifiers.alt && event.click_count == 1 {
            self.buffer.add_caret(offset);
            cx.notify();
            return;
        }
        self.buffer.clear_carets();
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

    fn scroll_wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        if crate::wheel_zoom::WheelZoom::wants(self.wheel_zoom.0, event) {
            cx.stop_propagation();
            let steps = self.wheel_zoom.1.steps(event, self.painted.line_height);
            for _ in 0..steps.unsigned_abs().min(8) {
                self.zoom(steps.signum() as i8, cx);
            }
            return;
        }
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
            // No ground of its own: the code tab lays the window's, so a
            // backdrop picture shows behind the code as it does the terminal.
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
                    this.leave_text(cx);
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
                    this.rest_on_text(event.position, cx);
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
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                this.scroll_wheel(event, cx);
            }))
            .children(self.render_find(cx))
            .child(
                canvas(
                    move |bounds, window, cx| super::draw::prepaint(&entity, bounds, window, cx),
                    move |bounds, gutter, window, cx| {
                        super::draw::paint(&painter, bounds, gutter, window, cx);
                    },
                )
                .flex_1()
                .min_h_0()
                .w_full(),
            )
            .children(self.render_blame_hover())
            .children(self.render_hunk(cx))
            .children(self.render_hover())
            .children(self.render_signature())
            .children(self.render_actions(cx))
            .children(self.render_blame())
            .children(self.render_diagnostic())
            .children(self.render_completions(cx))
            .into_any_element()
    }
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
        if range.is_none() && self.buffer.marked.is_none() {
            let pairs = self.assist.auto_close;
            self.buffer.at_each_caret(|buffer| {
                if !(pairs && buffer.type_paired(text)) {
                    buffer.insert(text);
                }
            });
        } else {
            self.buffer.clear_carets();
            self.buffer.compose(range, text, false, None);
        }
        self.edited(cx);
        self.typed(text, cx);
        self.signature_typed(text, cx);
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
        self.buffer.clear_carets();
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
