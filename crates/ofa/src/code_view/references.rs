//! A code tab's list of the places a symbol is used, and the field that
//! takes a symbol's new name. Shift-F12 asks the language server for the
//! references; they list under the text, each with its line read in the
//! background, and a click opens that place. F2 opens the rename field on
//! the word at the caret; Enter asks the server to rename it everywhere.
use crate::{
    HerdrWindow,
    browser::TabId,
    editor::EditorTarget,
    i18n::{tr, trf},
    lsp::Location,
    search_input::SearchInput,
};
use gpui::{prelude::*, *};
use std::path::{Path, PathBuf};

/// Characters of a reference's line shown.
const PREVIEW_CHARS: usize = 160;
/// Rows of the list in view at once.
const ROWS: usize = 12;
const ROW_HEIGHT: f32 = 22.;

/// One place listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reference {
    pub(crate) path: PathBuf,
    /// 1-based.
    pub(crate) line: u32,
    pub(crate) preview: String,
}

/// The references a tab lists.
pub(crate) struct References {
    pub(crate) found: Vec<Reference>,
    scroll: UniformListScrollHandle,
}

/// The rename field of a tab.
pub(crate) struct Renaming {
    offset: usize,
    input: Entity<SearchInput>,
}

/// The lines of `found`, read from their files. Blocking.
fn read_previews(found: Vec<Location>) -> Vec<Reference> {
    let mut texts: std::collections::HashMap<PathBuf, Option<String>> = Default::default();
    found
        .into_iter()
        .map(|place| {
            let text = texts
                .entry(place.path.clone())
                .or_insert_with(|| {
                    std::fs::metadata(&place.path)
                        .ok()
                        .filter(|metadata| metadata.len() <= 4 << 20)
                        .and_then(|_| std::fs::read_to_string(&place.path).ok())
                })
                .as_deref();
            let preview = text
                .and_then(|text| text.lines().nth(place.line as usize))
                .map(|line| line.trim().chars().take(PREVIEW_CHARS).collect())
                .unwrap_or_default();
            Reference {
                path: place.path,
                line: place.line.saturating_add(1),
                preview,
            }
        })
        .collect()
}

/// `path` relative to `root` when it is inside it.
fn shown(path: &Path, root: Option<&Path>) -> String {
    root.and_then(|root| path.strip_prefix(root).ok())
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

impl HerdrWindow {
    /// Lists `found` in tab `tab`, once their lines are read.
    pub(crate) fn show_references(
        &mut self,
        tab: TabId,
        found: Vec<Location>,
        cx: &mut Context<Self>,
    ) {
        if found.is_empty() {
            self.show_flash(crate::window::Flash::success(tr("No references found")), cx);
            return;
        }
        let read = cx
            .background_executor()
            .spawn(async move { read_previews(found) });
        cx.spawn(async move |this, cx| {
            let found = read.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(view) = this.code_views.get_mut(&tab) {
                    view.references = Some(References {
                        found,
                        scroll: UniformListScrollHandle::new(),
                    });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Opens the rename field on the word at `offset`.
    pub(crate) fn begin_symbol_rename(
        &mut self,
        tab: TabId,
        offset: usize,
        cx: &mut Context<Self>,
    ) {
        let (font, theme) = (self.config.ui.clone(), self.theme.clone());
        let Some(view) = self.code_views.get_mut(&tab) else {
            return;
        };
        let text = view.editor.read(cx).text();
        let word = |ch: char| ch.is_alphanumeric() || ch == '_';
        let start = text[..offset]
            .char_indices()
            .rev()
            .take_while(|(_, ch)| word(*ch))
            .last()
            .map_or(offset, |(at, _)| at);
        let end = text[offset..]
            .char_indices()
            .find(|(_, ch)| !word(*ch))
            .map_or(text.len(), |(at, _)| offset + at);
        let current = text[start..end].to_owned();
        if current.is_empty() {
            return;
        }
        let input = cx.new(|cx| {
            let mut input = SearchInput::new(cx);
            input.set_placeholder(tr("New name"), cx);
            input.set_appearance(font, theme, cx);
            input.set_text_selected(&current, cx);
            input
        });
        view.renaming = Some(Renaming { offset, input });
        view.focus_rename = true;
        cx.notify();
    }

    fn commit_symbol_rename(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.code_views.get_mut(&tab) else {
            return;
        };
        let Some(renaming) = view.renaming.take() else {
            return;
        };
        let focus = view.focus.clone();
        window.focus(&focus, cx);
        let name = renaming.input.read(cx).text().trim().to_owned();
        if !name.is_empty() {
            self.rename_symbol(tab, renaming.offset, &name, cx);
        }
        cx.notify();
    }

    fn cancel_symbol_rename(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.code_views.get_mut(&tab) {
            view.renaming = None;
            let focus = view.focus.clone();
            window.focus(&focus, cx);
            cx.notify();
        }
    }

    /// Focuses rename fields opened since the last tick, which had no
    /// window to focus them with.
    pub(crate) fn focus_symbol_renames(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for view in self.code_views.values_mut() {
            if std::mem::take(&mut view.focus_rename)
                && let Some(renaming) = &view.renaming
            {
                window.focus(&renaming.input.read(cx).focus.clone(), cx);
            }
        }
    }

    /// The rename field, when open.
    pub(super) fn render_symbol_rename(&self, tab: TabId, cx: &mut Context<Self>) -> Option<Div> {
        let view = self.code_views.get(&tab)?;
        let renaming = view.renaming.as_ref()?;
        let theme = &self.theme;
        Some(
            div()
                .debug_selector(|| "code-rename".into())
                .flex_none()
                .px(px(10.))
                .py(px(4.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(rgb(theme.active))
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(theme.muted))
                        .child(tr("Rename to")),
                )
                .child(div().flex_1().min_w_0().child(renaming.input.clone()))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "enter" => this.commit_symbol_rename(tab, window, cx),
                        "escape" => this.cancel_symbol_rename(tab, window, cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                })),
        )
    }

    /// The references list under the text, when there is one.
    pub(super) fn render_references(&self, tab: TabId, cx: &mut Context<Self>) -> Option<Div> {
        let view = self.code_views.get(&tab)?;
        let references = view.references.as_ref()?;
        let theme = &self.theme;
        let count = references.found.len();
        let height = ROW_HEIGHT * count.min(ROWS) as f32;
        Some(
            div()
                .debug_selector(|| "code-references".into())
                .flex_none()
                .flex()
                .flex_col()
                .border_t_1()
                .border_color(rgb(theme.active))
                .child(
                    div()
                        .px(px(10.))
                        .py(px(4.))
                        .flex()
                        .items_center()
                        .text_color(rgb(theme.muted))
                        .child(div().flex_1().child(trf("{} references", &[&count])))
                        .child(
                            div()
                                .id("code-references-close")
                                .debug_selector(|| "code-references-close".into())
                                .px_2()
                                .cursor_pointer()
                                .hover(|close| close.text_color(rgb(theme.foreground)))
                                .child(tr("Close"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(view) = this.code_views.get_mut(&tab) {
                                        view.references = None;
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .child(
                    uniform_list(
                        "code-references-list",
                        count,
                        cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                            let root = this.ide_root();
                            let Some(found) = this
                                .code_views
                                .get(&tab)
                                .and_then(|view| view.references.as_ref())
                                .map(|references| references.found.clone())
                            else {
                                return Vec::new();
                            };
                            range
                                .filter_map(|index| {
                                    let place = found.get(index)?.clone();
                                    let label = format!(
                                        "{}:{}",
                                        shown(&place.path, root.as_deref()),
                                        place.line
                                    );
                                    Some(
                                        div()
                                            .id(("code-reference", index))
                                            .debug_selector(move || {
                                                format!("code-reference-{index}")
                                            })
                                            .h(px(ROW_HEIGHT))
                                            .px(px(10.))
                                            .flex()
                                            .items_center()
                                            .gap(px(10.))
                                            .cursor_pointer()
                                            .hover(|row| row.bg(rgb(this.theme.active)))
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .max_w(px(320.))
                                                    .truncate()
                                                    .text_color(rgb(this
                                                        .theme
                                                        .ink(this.theme.palette[4])))
                                                    .child(label),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .child(place.preview.clone()),
                                            )
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                let target = EditorTarget {
                                                    path: place.path.clone(),
                                                    line: Some(place.line),
                                                };
                                                this.jump_to(&target, window, cx);
                                            })),
                                    )
                                })
                                .collect()
                        }),
                    )
                    .track_scroll(&references.scroll)
                    .h(px(height)),
                ),
        )
    }
}
