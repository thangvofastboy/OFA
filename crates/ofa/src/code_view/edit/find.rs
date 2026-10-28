//! The editor's bar above its text: Find, which selects each match in turn
//! and says how many there are, and Go to Line. Its field takes the
//! keyboard while it is open; Escape closes it and gives the keyboard back
//! to the text. Matching runs on the buffer, which is bounded by the file,
//! and stops at `MAX_MATCHES`.
use super::CodeEditor;
use crate::{
    i18n::{tr, trf},
    search_input::{self, SearchInput},
};
use gpui::{prelude::*, *};
use std::ops::Range;

/// Matches counted at most; the bar says "10000+" past it.
const MAX_MATCHES: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Find,
    Line,
}

pub(crate) struct Bar {
    pub(crate) mode: Mode,
    pub(crate) input: Entity<SearchInput>,
    /// The text looked for, as typed.
    query: String,
    matches: Vec<Range<usize>>,
    /// The match selected now, an index into `matches`.
    current: Option<usize>,
    _changed: Subscription,
}

impl CodeEditor {
    /// Opens Go to Line, as the status bar's position does when clicked.
    pub(crate) fn open_go_to_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_find(Mode::Line, window, cx);
    }

    /// Opens the bar in `mode`, or brings the keyboard back to it. Find
    /// starts from the selected text when it is on one line.
    pub(super) fn open_find(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let seed = (mode == Mode::Find)
            .then(|| self.buffer.selected())
            .filter(|selected| !selected.is_empty() && !selected.contains('\n'))
            .map(str::to_owned);
        if self.find.as_ref().is_none_or(|bar| bar.mode != mode) {
            let font = self.font.clone();
            let theme = self.theme.clone();
            let placeholder = match mode {
                Mode::Find => tr("Find in file"),
                Mode::Line => tr("Go to line"),
            };
            let input = cx.new(|cx| {
                let mut input = SearchInput::new(cx);
                input.set_placeholder(placeholder, cx);
                input.set_appearance(font, theme, cx);
                input
            });
            let changed = cx.subscribe(&input, |this, _, _: &search_input::Changed, cx| {
                this.find_changed(cx);
            });
            self.find = Some(Bar {
                mode,
                input,
                query: String::new(),
                matches: Vec::new(),
                current: None,
                _changed: changed,
            });
        }
        let Some(bar) = &self.find else {
            return;
        };
        let input = bar.input.clone();
        if let Some(seed) = seed {
            input.update(cx, |input, cx| input.set_text_selected(&seed, cx));
        }
        window.focus(&input.read(cx).focus.clone(), cx);
        cx.notify();
    }

    /// Closes the bar and gives the keyboard back to the text.
    pub(crate) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The query changed: matches are found again, and the first at or
    /// after the selection is selected.
    fn find_changed(&mut self, cx: &mut Context<Self>) {
        let Some(bar) = self.find.as_mut() else {
            return;
        };
        if bar.mode != Mode::Find {
            return;
        }
        bar.query = bar.input.read(cx).text().to_owned();
        self.refresh_matches();
        self.show_match(cx);
    }

    /// Finds the query again in the text as it is now, the current match
    /// being the first at or after the selection. Typing in the text moves
    /// every match after it, so this runs after each edit too.
    pub(super) fn refresh_matches(&mut self) {
        let Some(bar) = self.find.as_mut().filter(|bar| bar.mode == Mode::Find) else {
            return;
        };
        bar.matches = self.buffer.find_all(&bar.query, MAX_MATCHES);
        let from = self.buffer.selection().start;
        bar.current = bar
            .matches
            .iter()
            .position(|found| found.start >= from)
            .or((!bar.matches.is_empty()).then_some(0));
    }

    /// Selects the next match, or the one before with `back`, wrapping
    /// round the file. With no bar open, F3 has nothing to look for.
    pub(super) fn step_find(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some(bar) = self.find.as_mut().filter(|bar| bar.mode == Mode::Find) else {
            return;
        };
        let count = bar.matches.len();
        if count == 0 {
            return;
        }
        bar.current = Some(match bar.current {
            Some(current) if back => (current + count - 1) % count,
            Some(current) => (current + 1) % count,
            None => 0,
        });
        self.show_match(cx);
    }

    fn show_match(&mut self, cx: &mut Context<Self>) {
        let found = self
            .find
            .as_ref()
            .and_then(|bar| bar.matches.get(bar.current?).cloned());
        if let Some(found) = found {
            self.buffer.select_range(found);
            self.painted.center = true;
            self.reveal = true;
        }
        cx.notify();
    }

    /// Enter in the bar: the next match, or the line typed.
    fn submit_find(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bar) = &self.find else {
            return;
        };
        match bar.mode {
            Mode::Find => self.step_find(back, cx),
            Mode::Line => {
                let typed = bar.input.read(cx).text().trim().parse::<u32>();
                if let Ok(line) = typed {
                    self.go_to(line.max(1), cx);
                    self.close_find(window, cx);
                }
            }
        }
    }

    /// "3 of 12", "No results", or the lines a Go to Line can reach.
    fn find_status(&self, bar: &Bar) -> String {
        match bar.mode {
            Mode::Line => trf("1 to {}", &[&self.buffer.line_count()]),
            Mode::Find if bar.matches.is_empty() => tr("No results").to_owned(),
            Mode::Find => {
                let total = match bar.matches.len() {
                    MAX_MATCHES => format!("{MAX_MATCHES}+"),
                    count => count.to_string(),
                };
                let current = bar.current.map_or(0, |current| current + 1);
                trf("{} of {}", &[&current, &total])
            }
        }
    }

    /// The bar, when it is open.
    pub(super) fn render_find(&self, cx: &mut Context<Self>) -> Option<Div> {
        let bar = self.find.as_ref()?;
        let theme = &self.theme;
        Some(
            div()
                .debug_selector(|| "code-find".into())
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(10.))
                .py(px(4.))
                .bg(rgb(theme.surface))
                .border_b_1()
                .border_color(rgb(theme.active))
                // A press here stays here, rather than moving the caret.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "enter" => this.submit_find(event.keystroke.modifiers.shift, window, cx),
                        "escape" => this.close_find(window, cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                .child(div().flex_1().min_w_0().child(bar.input.clone()))
                .child(
                    div()
                        .debug_selector(|| "code-find-status".into())
                        .flex_none()
                        .text_color(rgb(theme.muted))
                        .child(self.find_status(bar)),
                ),
        )
    }
}
