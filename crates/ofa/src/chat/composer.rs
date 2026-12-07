//! The chat's box to write in: several lines, wrapped to its width, that
//! grows up to a few rows and then scrolls. Enter sends; Shift-Enter starts
//! a new line. Text arrives through the platform input method, so Telex,
//! VNI and other IMEs compose in place, and the edits, undo, and grapheme
//! handling are the code editor's own [`Buffer`].
use crate::{
    actions,
    code_view::{buffer::Buffer, shown::Shown},
    config::{FontConfig, Theme},
    fonts::StyledFont,
    input::ViewInputHandler,
};
use gpui::{prelude::*, *};
use std::ops::Range;

/// Rows the box grows to before it scrolls.
const MAX_ROWS: usize = 8;

/// Enter was pressed: the owner sends the text.
pub(crate) struct Submit;

impl EventEmitter<Submit> for Composer {}

/// One line of the text, as last shaped: where it starts in the text, its
/// drawn form, its wrapped layout, and how far down the box it begins.
struct Line {
    start: usize,
    shown: Shown,
    wrapped: Option<WrappedLine>,
    top: Pixels,
    rows: usize,
}

pub(crate) struct Composer {
    pub(crate) focus: FocusHandle,
    buffer: Buffer,
    placeholder: SharedString,
    font: FontConfig,
    theme: Theme,
    lines: Vec<Line>,
    /// The text area as last painted.
    bounds: Option<Bounds<Pixels>>,
    /// Visual rows the text took when last shaped, which sets the height.
    rows: usize,
    scroll: Pixels,
    selecting: bool,
}

impl Composer {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            buffer: Buffer::new(""),
            placeholder: SharedString::default(),
            font: crate::config::Config::default().ui,
            theme: Theme::default(),
            lines: Vec::new(),
            bounds: None,
            rows: 1,
            scroll: px(0.),
            selecting: false,
        }
    }

    pub(crate) fn text(&self) -> &str {
        self.buffer.text()
    }

    pub(crate) fn clear(&mut self, cx: &mut Context<Self>) {
        self.set_text("", cx);
    }

    /// Replaces the text, with the cursor at its end and no undo history.
    pub(crate) fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.buffer = Buffer::new(text);
        self.buffer.move_to_end(false);
        self.scroll = px(0.);
        cx.notify();
    }

    pub(crate) fn set_placeholder(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.placeholder != text {
            self.placeholder = text.to_owned().into();
            cx.notify();
        }
    }

    pub(crate) fn set_appearance(
        &mut self,
        font: FontConfig,
        theme: Theme,
        cx: &mut Context<Self>,
    ) {
        if self.font != font || self.theme != theme {
            self.font = font;
            self.theme = theme;
            cx.notify();
        }
    }

    fn line_height(&self) -> Pixels {
        px(self.font.line_height())
    }

    /// Where source `offset` is drawn, relative to the text area's top left
    /// before scrolling, if its line is shaped.
    fn point_of(&self, offset: usize) -> Option<Point<Pixels>> {
        let line = self.lines.iter().rev().find(|line| line.start <= offset)?;
        let local = line.shown.drawn(offset - line.start);
        let at = match &line.wrapped {
            Some(wrapped) => wrapped.position_for_index(local, self.line_height())?,
            None => point(px(0.), px(0.)),
        };
        Some(point(at.x, at.y + line.top))
    }

    /// The source offset nearest to `position`, in window coordinates.
    fn offset_at(&self, position: Point<Pixels>) -> usize {
        let Some(bounds) = self.bounds else {
            return self.buffer.cursor;
        };
        let x = (position.x - bounds.left()).max(px(0.));
        let y = (position.y - bounds.top() + self.scroll).max(px(0.));
        let height = self.line_height();
        let Some(line) = self
            .lines
            .iter()
            .rev()
            .find(|line| line.top <= y)
            .or_else(|| self.lines.first())
        else {
            return 0;
        };
        let local = match &line.wrapped {
            Some(wrapped) => {
                let within = point(x, (y - line.top).min(height * line.rows as f32 - px(1.)));
                match wrapped.closest_index_for_position(within, height) {
                    Ok(index) | Err(index) => index,
                }
            }
            None => 0,
        };
        line.start + line.shown.source(local)
    }

    /// Moves the caret one visual row up or down, keeping its x.
    fn move_rows(&mut self, rows: f32, extend: bool) {
        let Some(at) = self.point_of(self.buffer.cursor) else {
            self.buffer.move_rows(rows as isize, extend);
            return;
        };
        let Some(bounds) = self.bounds else {
            return;
        };
        let target = at.y + self.line_height() * rows;
        let offset = if target < px(0.) {
            0
        } else {
            let position = point(
                bounds.left() + at.x,
                bounds.top() + target - self.scroll + self.line_height() / 2.,
            );
            let total = self.line_height() * self.rows as f32;
            if target >= total {
                self.buffer.text().len()
            } else {
                self.offset_at(position)
            }
        };
        self.buffer.select_to(offset, extend);
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The input method owns every key while it composes.
        if self.buffer.marked.is_some() {
            return;
        }
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let mac = cfg!(target_os = "macos");
        let primary = if mac {
            modifiers.platform && !modifiers.control && !modifiers.alt
        } else {
            modifiers.control && !modifiers.platform && !modifiers.alt
        };
        let word = if mac {
            modifiers.alt && !modifiers.platform && !modifiers.control
        } else {
            modifiers.control && !modifiers.platform && !modifiers.alt
        };
        let plain = !modifiers.platform && !modifiers.control && !modifiers.alt;
        let extend = modifiers.shift;
        let buffer = &mut self.buffer;
        match key {
            // Selected, then deleted, so Undo brings the message back.
            _ if actions::clears_input(key, modifiers) => {
                buffer.select_all();
                buffer.delete_backward(false);
            }
            "enter" if plain && !extend => {
                cx.emit(Submit);
            }
            "enter" if plain => buffer.insert("\n"),
            // A tab has no place in a message, and must not reach the pane.
            "tab" if plain => {}
            "a" if primary && !extend => buffer.select_all(),
            "c" | "x" if primary && !extend => {
                let selected = buffer.selected().to_owned();
                if !selected.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(selected));
                    if key == "x" {
                        buffer.cut();
                    }
                }
            }
            "v" if primary && !extend => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    buffer.insert(&text);
                }
            }
            "z" if primary => {
                if extend {
                    buffer.redo();
                } else {
                    buffer.undo();
                }
            }
            "backspace" if primary && mac => buffer.delete_to_line_start(),
            "backspace" if word || primary => buffer.delete_backward(true),
            "delete" if word || primary => buffer.delete_forward(true),
            "backspace" if plain => buffer.delete_backward(false),
            "delete" if plain => buffer.delete_forward(false),
            "left" if primary && mac => buffer.move_home(extend),
            "right" if primary && mac => buffer.move_end(extend),
            "up" if primary && mac => buffer.move_to_start(extend),
            "down" if primary && mac => buffer.move_to_end(extend),
            "left" if word || primary => buffer.move_left(extend, true),
            "right" if word || primary => buffer.move_right(extend, true),
            "left" if plain => buffer.move_left(extend, false),
            "right" if plain => buffer.move_right(extend, false),
            "home" if plain => buffer.move_home(extend),
            "end" if plain => buffer.move_end(extend),
            "up" if plain => self.move_rows(-1., extend),
            "down" if plain => self.move_rows(1., extend),
            _ => return,
        }
        cx.stop_propagation();
        window.prevent_default();
        cx.notify();
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        if self.buffer.marked.is_some() {
            return;
        }
        let offset = self.offset_at(event.position);
        if event.click_count >= 2 {
            self.buffer.select_word(offset);
        } else {
            self.buffer.select_to(offset, event.modifiers.shift);
        }
        self.selecting = true;
        cx.notify();
    }

    /// Shapes each line at `width`, as the next paint draws them.
    fn shape(&mut self, width: Pixels, window: &mut Window) {
        let font = window.text_style().font();
        let size = px(self.font.size);
        let height = self.line_height();
        let color: Hsla = rgb(self.theme.foreground).into();
        let marked = self.buffer.marked.clone();
        let mut top = px(0.);
        let mut lines = Vec::with_capacity(self.buffer.line_count());
        for row in 0..self.buffer.line_count() {
            let range = self.buffer.line_range(row);
            let shown = Shown::new(&self.buffer.text()[range.clone()]);
            let run = |len, underline: bool| TextRun {
                len,
                font: font.clone(),
                color,
                background_color: None,
                underline: underline.then_some(UnderlineStyle {
                    color: Some(color),
                    thickness: px(1.),
                    wavy: false,
                }),
                strikethrough: None,
            };
            let runs: Vec<TextRun> = match marked.clone().map(|marked| {
                let start = marked.start.clamp(range.start, range.end) - range.start;
                let end = marked.end.clamp(range.start, range.end) - range.start;
                shown.drawn_range(start..end)
            }) {
                Some(marked) if !marked.is_empty() => vec![
                    run(marked.start, false),
                    run(marked.len(), true),
                    run(shown.text.len() - marked.end, false),
                ],
                _ => vec![run(shown.text.len(), false)],
            };
            let wrapped = (!shown.text.is_empty())
                .then(|| {
                    window
                        .text_system()
                        .shape_text(shown.text.clone().into(), size, &runs, Some(width), None)
                        .ok()
                        .and_then(|mut lines| lines.pop())
                })
                .flatten();
            let rows = wrapped
                .as_ref()
                .map_or(1, |wrapped| wrapped.wrap_boundaries.len() + 1);
            lines.push(Line {
                start: range.start,
                shown,
                wrapped,
                top,
                rows,
            });
            top += height * rows as f32;
        }
        self.rows = lines.iter().map(|line| line.rows).sum::<usize>().max(1);
        self.lines = lines;
    }
}

impl Focusable for Composer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Composer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let painter = entity.clone();
        let height = self.line_height() * self.rows.clamp(1, MAX_ROWS) as f32;
        div()
            .debug_selector(|| "chat-composer".into())
            .w_full()
            .text_font(&self.font)
            .text_size(px(self.font.size))
            .line_height(self.line_height())
            .text_color(rgb(self.theme.foreground))
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key_down))
            .on_action(cx.listener(|this, _: &actions::Paste, window, cx| {
                this.key_down(&actions::edit_key("v"), window, cx);
            }))
            .on_action(cx.listener(|this, _: &actions::Copy, window, cx| {
                this.key_down(&actions::edit_key("c"), window, cx);
            }))
            .on_action(cx.listener(|this, _: &actions::Cut, window, cx| {
                this.key_down(&actions::edit_key("x"), window, cx);
            }))
            .on_action(cx.listener(|this, _: &actions::SelectAll, window, cx| {
                this.key_down(&actions::edit_key("a"), window, cx);
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.selecting && this.buffer.marked.is_none() {
                    let offset = this.offset_at(event.position);
                    this.buffer.select_to(offset, true);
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
            .child(
                div().debug_selector(|| "chat-composer-text".into()).child(
                    canvas(
                        move |bounds, window, cx| {
                            entity.update(cx, |this, _| {
                                let before = this.rows;
                                this.shape(bounds.size.width, window);
                                if before != this.rows {
                                    window.refresh();
                                }
                            });
                        },
                        move |bounds, _, window, cx| paint(&painter, bounds, window, cx),
                    )
                    .w_full()
                    .h(height),
                ),
            )
    }
}

fn paint(entity: &Entity<Composer>, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    entity.update(cx, |this, cx| {
        let height = this.line_height();
        let focused = this.focus.is_focused(window);
        // Keep the caret in view.
        if let Some(caret) = this.point_of(this.buffer.cursor) {
            if caret.y < this.scroll {
                this.scroll = caret.y;
            } else if caret.y + height > this.scroll + bounds.size.height {
                this.scroll = caret.y + height - bounds.size.height;
            }
        }
        let total = height * this.rows as f32;
        this.scroll = this
            .scroll
            .clamp(px(0.), (total - bounds.size.height).max(px(0.)));
        this.bounds = Some(bounds);
        window.handle_input(&this.focus, ViewInputHandler::new(bounds, cx.entity()), cx);
        let origin = point(bounds.left(), bounds.top() - this.scroll);
        let theme = this.theme.clone();
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if this.buffer.text().is_empty() && !this.placeholder.is_empty() {
                let run = TextRun {
                    len: this.placeholder.len(),
                    font: window.text_style().font(),
                    color: rgb(theme.muted).into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window.text_system().shape_line(
                    this.placeholder.clone(),
                    px(this.font.size),
                    &[run],
                    None,
                );
                let _ = line.paint(bounds.origin, height, TextAlign::Left, None, window, cx);
            }
            let selection = this.buffer.selection();
            if focused && !selection.is_empty() {
                let tint = rgba((theme.palette[4] << 8) | 0x66);
                for (start, end) in selection_rows(this, selection, bounds.size.width) {
                    window.paint_quad(fill(
                        Bounds::from_corners(origin + start, origin + end),
                        tint,
                    ));
                }
            }
            for line in &this.lines {
                if let Some(wrapped) = &line.wrapped {
                    let at = point(origin.x, origin.y + line.top);
                    let _ = wrapped.paint(at, height, TextAlign::Left, None, window, cx);
                }
            }
            if focused && let Some(caret) = this.point_of(this.buffer.cursor) {
                crate::caret::paint(
                    window,
                    &theme,
                    origin + caret,
                    height,
                    px(this.font.size * 0.55),
                );
            }
        });
    });
}

/// The rectangles a selection covers, each as its top left and bottom
/// right relative to the unscrolled text: part of the first row, whole rows
/// between, part of the last.
fn selection_rows(
    composer: &Composer,
    selection: Range<usize>,
    width: Pixels,
) -> Vec<(Point<Pixels>, Point<Pixels>)> {
    let height = composer.line_height();
    let (Some(start), Some(end)) = (
        composer.point_of(selection.start),
        composer.point_of(selection.end),
    ) else {
        return Vec::new();
    };
    if start.y == end.y {
        return vec![(start, point(end.x, end.y + height))];
    }
    let mut rows = vec![(start, point(width, start.y + height))];
    let mut y = start.y + height;
    while y < end.y {
        rows.push((point(px(0.), y), point(width, y + height)));
        y += height;
    }
    rows.push((
        point(px(0.), end.y),
        point(end.x.max(px(4.)), end.y + height),
    ));
    rows
}

impl EntityInputHandler for Composer {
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
        self.buffer.compose(range, text, false, None);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.compose(range, text, true, selection);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let bounds = self.bounds?;
        let range = self.buffer.byte_range(range);
        let start = self.point_of(range.start)?;
        let end = self
            .point_of(range.end)
            .filter(|end| end.y == start.y)
            .unwrap_or(start);
        let origin = point(bounds.left(), bounds.top() - self.scroll);
        Some(Bounds::from_corners(
            origin + start,
            origin + point(end.x.max(start.x), start.y + self.line_height()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.bounds?;
        Some(self.buffer.utf16(self.offset_at(position)))
    }
}
