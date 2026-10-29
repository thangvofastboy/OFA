//! The picker paints ranked rows; ranking and input live elsewhere.

use super::{CodeSearch, Mode, Status, Toggle, rank};
use crate::i18n::{tr, trf};
use crate::{HerdrWindow, code_index::Change, config::Theme};
use gpui::{prelude::*, *};
use std::time::SystemTime;

/// How long ago a change was last written, as `5m` or `3h`.
fn age(modified: Option<SystemTime>) -> Option<String> {
    let seconds = SystemTime::now().duration_since(modified?).ok()?.as_secs();
    Some(match seconds {
        0..60 => tr("just now").into(),
        60..3600 => trf("{}m ago", &[&(seconds / 60)]),
        3600..86_400 => trf("{}h ago", &[&(seconds / 3600)]),
        _ => trf("{}d ago", &[&(seconds / 86_400)]),
    })
}

/// What a changed file's row says under its path.
fn changed_detail(change: &Change) -> String {
    match (age(change.modified), change.new) {
        (Some(age), true) => trf("New {}", &[&age]),
        (Some(age), false) => trf("Changed {}", &[&age]),
        (None, true) => tr("New").into(),
        (None, false) => tr("Changed").into(),
    }
}

/// A changed file's line counts, or `new` for a file Git does not track.
fn change_badge(theme: &Theme, change: &Change) -> Div {
    let badge = div().flex().gap(px(6.));
    match change.counts {
        _ if change.new => badge
            .text_color(rgb(crate::menu::online(theme)))
            .child(tr("new")),
        Some((added, removed)) => badge
            .child(
                div()
                    .text_color(rgb(crate::menu::online(theme)))
                    .child(format!("+{added}")),
            )
            .child(
                div()
                    .text_color(crate::menu::danger(theme))
                    .child(format!("\u{2212}{removed}")),
            ),
        None => badge.text_color(rgb(theme.muted)).child(tr("binary")),
    }
}

impl HerdrWindow {
    fn code_search_header(&self, code: &CodeSearch, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let counted = code.index.as_ref().map(|index| match code.mode {
            Mode::Symbols => index.symbols().len(),
            Mode::All => index.symbols().len() + index.files().len(),
            Mode::Files | Mode::Text | Mode::Recent => index.files().len(),
        });
        let lines = &code.lines;
        let summary = match (&code.status, counted) {
            (Status::Failed(_), _) => String::new(),
            (Status::Locating, _) | (Status::Indexing, None) => {
                tr("Reading the checkout...").into()
            }
            (_, Some(_)) if code.mode == Mode::Text => match code.text_task {
                Some(_) => tr("Searching...").into(),
                None if code.query.trim().is_empty() => String::new(),
                None => {
                    let more = if lines.truncated { "+" } else { "" };
                    let shown = format!("{}{more}", lines.hits.len());
                    let (files, read) = (lines.file_count(), lines.searched);
                    match lines.indexed {
                        true => trf(
                            "{} lines in {} files, {} read with the index",
                            &[&shown, &files, &read],
                        ),
                        false => trf(
                            "{} lines in {} files, {} searched",
                            &[&shown, &files, &read],
                        ),
                    }
                }
            },
            (_, Some(count)) => {
                let shown = code.hits.len();
                let more = if shown == rank::MAX_HITS { "+" } else { "" };
                let partial = code
                    .index
                    .as_ref()
                    .filter(|index| index.truncated())
                    .map_or("", |_| tr(" (checkout too large, some left out)"));
                trf("{} of {}", &[&format!("{shown}{more}"), &count]) + partial
            }
            (Status::Ready, None) => String::new(),
        };
        let root = code
            .index
            .as_ref()
            .map(|index| index.root().display().to_string())
            .unwrap_or_default();
        div()
            .flex_none()
            .p(px(16.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(self.config.ui.size * 1.35))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(match code.mode {
                                Mode::All => tr("Search Everywhere"),
                                Mode::Symbols => tr("Go to Symbol"),
                                Mode::Files => tr("Go to File"),
                                Mode::Text => tr("Find in Files"),
                                Mode::Recent => tr("Recent Files"),
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(theme.muted))
                            .child(root),
                    ),
            )
            .child(
                div()
                    .pt(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().flex_1().min_w_0().child(code.search.clone()))
                    .when(code.mode == Mode::Text, |row| {
                        row.child(self.text_toggle(
                            Toggle::Case,
                            "Aa",
                            tr("Match case (Alt-C)"),
                            code.options.case_sensitive,
                            cx,
                        ))
                        .child(self.text_toggle(
                            Toggle::Word,
                            "W",
                            tr("Whole words (Alt-W)"),
                            code.options.whole_word,
                            cx,
                        ))
                        .child(self.text_toggle(
                            Toggle::Regex,
                            ".*",
                            tr("Regular expression (Alt-X)"),
                            code.options.regex,
                            cx,
                        ))
                        .child(self.replace_toggle(code, cx))
                    }),
            )
            .children(self.render_replace(code, cx))
            .children(self.render_undo_replace(code, cx))
            .children(code.scope.clone().map(|scope| {
                div()
                    .debug_selector(|| "code-search-scope".into())
                    .pt(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(rgb(theme.muted))
                    .child(trf("In folder {}", &[&format!("{scope}/")]))
                    .child(
                        div()
                            .id("code-search-scope-clear")
                            .debug_selector(|| "code-search-scope-clear".into())
                            .px_1()
                            .rounded(px(crate::config::corners::small()))
                            .cursor_pointer()
                            .hover(|clear| clear.bg(rgb(theme.active)))
                            .child("\u{2715}")
                            .on_click(
                                cx.listener(|this, _, _, cx| this.clear_code_search_scope(cx)),
                            ),
                    )
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .pt(px(10.))
                    .children(Mode::ALL.iter().copied().map(|mode| {
                        div()
                            .id(("code-search-mode", mode as usize))
                            .debug_selector(move || {
                                format!("code-search-mode-{}", mode.label().to_lowercase())
                            })
                            .px_2()
                            .py_1()
                            .rounded(px(crate::config::corners::control()))
                            .cursor_pointer()
                            .when(mode == code.mode, |tab| tab.bg(rgb(theme.active)))
                            .hover(|tab| tab.bg(rgb(theme.active)))
                            .child(tr(mode.label()))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.set_code_search_mode(mode, window, cx);
                            }))
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_right()
                            .text_color(rgb(theme.muted))
                            .child(summary),
                    ),
            )
    }

    /// The button that shows the replace field, lit while it shows.
    fn replace_toggle(&self, code: &CodeSearch, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let on = code.replacing.is_some();
        div()
            .id("code-search-replace")
            .debug_selector(|| "code-search-replace".into())
            .flex_none()
            .px_2()
            .py_1()
            .rounded(px(crate::config::corners::small()))
            .cursor_pointer()
            .border_1()
            .border_color(rgb(if on { theme.primary() } else { theme.active }))
            .when(on, |toggle| toggle.bg(rgb(theme.active)))
            .text_color(rgb(if on { theme.foreground } else { theme.muted }))
            .hover(|toggle| toggle.bg(rgb(theme.active)))
            .tooltip(self.hint(tr("Replace (Alt-R)")))
            .child(tr("Replace"))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_replace(window, cx)))
    }

    /// One of the Text tab's toggles, lit while it is on.
    fn text_toggle(
        &self,
        toggle: Toggle,
        label: &'static str,
        hint: &'static str,
        on: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let id = match toggle {
            Toggle::Case => "code-search-case",
            Toggle::Word => "code-search-word",
            Toggle::Regex => "code-search-regex",
        };
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex_none()
            .px_2()
            .py_1()
            .rounded(px(crate::config::corners::small()))
            .cursor_pointer()
            .border_1()
            .border_color(rgb(if on { theme.primary() } else { theme.active }))
            .when(on, |toggle| toggle.bg(rgb(theme.active)))
            .text_color(rgb(if on { theme.foreground } else { theme.muted }))
            .hover(|toggle| toggle.bg(rgb(theme.active)))
            .tooltip(self.hint(hint))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_text_option(toggle, cx)))
    }

    /// A matching line of the Text tab: its file and line, then the line
    /// with the match lit.
    fn code_search_line(
        &self,
        code: &CodeSearch,
        row: usize,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let hit = code.lines.hits.get(row)?;
        let path = code.lines.path(row)?;
        let matched = HighlightStyle {
            color: Some(rgb(self.theme.primary()).into()),
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        };
        let preview = self.replace_preview(code, row, cx).unwrap_or_else(|| {
            StyledText::new(SharedString::from(hit.preview.clone()))
                .with_highlights([(hit.found.clone(), matched)])
        });
        let replace = (code.replacing.is_some() && row == code.selected)
            .then(|| self.row_replace_button(row, cx));
        Some(
            div()
                .id(row)
                .debug_selector(move || format!("code-search-row-{row}"))
                .w_full()
                .h(px(self.config.ui.line_height() * 2. + 12.))
                .px(px(16.))
                .flex()
                .flex_col()
                .justify_center()
                .cursor_pointer()
                .when(row == code.selected, |div| div.bg(rgb(self.theme.active)))
                .hover(|s| s.bg(rgb(self.theme.active)))
                .child(
                    div()
                        .truncate()
                        .font_family(self.config.terminal.family.clone())
                        .child(preview),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(rgb(self.theme.muted))
                                .child(format!("{path}:{}", hit.line)),
                        )
                        .children(replace),
                )
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    let viewer = crate::host_keys::secondary(&event.modifiers());
                    this.activate_code_search(row, viewer, window, cx);
                })),
        )
    }

    fn code_search_row(
        &self,
        code: &CodeSearch,
        row: usize,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        if code.mode == Mode::Text {
            return self.code_search_line(code, row, cx);
        }
        let hit = code.hits.get(row)?;
        let index = code.index.as_ref()?;
        let label: SharedString = rank::label(index, hit.of, hit.item).to_owned().into();
        let theme = &self.theme;
        let (detail, badge) = match hit.of {
            Mode::Symbols => {
                let symbol = index.symbols().get(hit.item)?;
                let file = index.files().get(symbol.file)?;
                let changed = index
                    .change(symbol.file)
                    .map_or("", |_| tr("  \u{00b7} changed"));
                let badge = div()
                    .text_color(rgb(theme.muted))
                    .child(symbol.kind.label());
                (format!("{file}:{}{changed}", symbol.line), badge)
            }
            Mode::Files | Mode::All | Mode::Text | Mode::Recent => match index.change(hit.item) {
                Some(change) => (changed_detail(change), change_badge(theme, change)),
                None => (String::new(), div()),
            },
        };
        let matched = HighlightStyle {
            color: Some(rgb(self.theme.primary()).into()),
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        };
        let label = StyledText::new(label)
            .with_highlights(hit.highlights.iter().map(|range| (range.clone(), matched)));
        Some(
            div()
                .id(row)
                .debug_selector(move || format!("code-search-row-{row}"))
                .w_full()
                .h(px(self.config.ui.line_height() * 2. + 12.))
                .px(px(16.))
                .flex()
                .items_center()
                .gap(px(12.))
                .cursor_pointer()
                .when(row == code.selected, |div| div.bg(rgb(self.theme.active)))
                .hover(|s| s.bg(rgb(self.theme.active)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(label))
                        .when(!detail.is_empty(), |column| {
                            column.child(
                                div()
                                    .truncate()
                                    .text_color(rgb(self.theme.muted))
                                    .child(detail),
                            )
                        }),
                )
                .child(badge.flex_none())
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    let viewer = crate::host_keys::secondary(&event.modifiers());
                    this.activate_code_search(row, viewer, window, cx);
                })),
        )
    }

    pub(crate) fn render_code_search(&self, cx: &mut Context<Self>) -> Div {
        let Some(code) = &self.menu.code_search else {
            return div();
        };
        let theme = &self.theme;
        let empty = match &code.status {
            Status::Failed(error) => Some(error.clone()),
            Status::Locating | Status::Indexing if code.index.is_none() => None,
            _ if code.mode == Mode::Text => match &code.lines.error {
                Some(error) => Some(error.clone()),
                None if code.query.trim().is_empty() => {
                    Some(tr("Type to search every file of the project.").into())
                }
                None if code.lines.hits.is_empty() && code.text_task.is_none() => {
                    Some(tr("No matching lines.").into())
                }
                None => None,
            },
            _ if code.hits.is_empty() && code.rank_task.is_none() => Some(match code.mode {
                Mode::Symbols => tr("No matching symbols.").into(),
                Mode::Files | Mode::All => tr("No matching files.").into(),
                Mode::Text => tr("No matching lines.").into(),
                Mode::Recent => tr("No files opened recently.").into(),
            }),
            _ => None,
        };
        let rows = code.row_count();
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.code_search_header(code, cx))
            .when_some(empty, |panel, text| {
                panel.child(
                    div()
                        .debug_selector(|| "code-search-empty".into())
                        .flex_1()
                        .p(px(16.))
                        .text_color(rgb(theme.muted))
                        .child(text),
                )
            })
            .when(rows > 0, |panel| {
                panel.child(
                    uniform_list(
                        "code-search-results",
                        rows,
                        cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                            let Some(code) = &this.menu.code_search else {
                                return Vec::new();
                            };
                            range
                                .filter_map(|row| this.code_search_row(code, row, cx))
                                .collect()
                        }),
                    )
                    .track_scroll(&code.scroll)
                    .flex_1()
                    .min_h_0(),
                )
            })
            .child(
                div()
                    .flex_none()
                    .px(px(16.))
                    .py(px(10.))
                    .border_t_1()
                    .border_color(rgb(theme.active))
                    .text_color(rgb(theme.muted))
                    .child(if cfg!(target_os = "macos") {
                        tr("↑ / ↓ navigate · Tab next tab · Enter editor · ⌘Enter viewer · Esc cancel")
                    } else {
                        tr("↑ / ↓ navigate · Tab next tab · Enter editor · Ctrl-Enter viewer · Esc cancel")
                    }),
            )
    }
}
