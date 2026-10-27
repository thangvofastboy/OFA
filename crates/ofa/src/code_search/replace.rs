//! Replace in Files, in the picker's Text tab: a field for what each match
//! becomes, a preview of it on every listed line, and two ways to apply it.
//! Replace on a line rewrites that line's matches; Replace All rewrites
//! every match in the files searched, not only the lines listed, after
//! asking, and first takes a checkpoint of the checkout so the change can
//! be rolled back. Files open with unsaved edits are left alone. The
//! writing runs on the background executor; the search runs again after.
use super::{CodeSearch, Mode, rank::within};
use crate::{
    HerdrWindow,
    i18n::{tr, trf},
    search_input::{Changed, SearchInput},
    search_scope::Exclusions,
    text_search::{self, Replacement},
    window::Flash,
};
use gpui::{prelude::*, *};
use std::{collections::HashSet, sync::atomic::AtomicBool};

/// The replace field and the state around it.
pub(crate) struct Replacing {
    pub(super) input: Entity<SearchInput>,
    /// Replace All was pressed and waits for its confirmation.
    pub(super) confirming: bool,
    /// A replacement is being written.
    pub(super) busy: bool,
    _changed: Subscription,
}

impl CodeSearch {
    /// What each match becomes, while the replace field shows.
    pub(super) fn replacement(&self, cx: &App) -> Option<Replacement> {
        let replacing = self.replacing.as_ref()?;
        Some(Replacement {
            text: replacing.input.read(cx).text().to_owned(),
            expand: self.options.regex,
        })
    }
}

impl HerdrWindow {
    /// Shows the replace field, focused, or hides it.
    pub(crate) fn toggle_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(code) = &mut self.menu.code_search else {
            return;
        };
        if code.mode != Mode::Text {
            return;
        }
        if code.replacing.take().is_some() {
            window.focus(&code.search.read(cx).focus.clone(), cx);
            cx.notify();
            return;
        }
        let (font, theme) = (self.config.ui.clone(), self.theme.clone());
        let input = cx.new(|cx| {
            let mut input = SearchInput::new(cx);
            input.set_placeholder(tr("Replace with..."), cx);
            input.set_appearance(font, theme, cx);
            input
        });
        let changed = cx.subscribe(&input, |_, _, _: &Changed, cx| cx.notify());
        window.focus(&input.read(cx).focus.clone(), cx);
        if let Some(code) = &mut self.menu.code_search {
            code.replacing = Some(Replacing {
                input,
                confirming: false,
                busy: false,
                _changed: changed,
            });
        }
        cx.notify();
    }

    fn set_replacing(&mut self, change: impl FnOnce(&mut Replacing), cx: &mut Context<Self>) {
        if let Some(replacing) = self
            .menu
            .code_search
            .as_mut()
            .and_then(|code| code.replacing.as_mut())
        {
            change(replacing);
        }
        cx.notify();
    }

    /// Files open in code tabs with unsaved edits, relative to `root`.
    fn busy_files(&self, root: &std::path::Path, cx: &App) -> HashSet<String> {
        self.code_views
            .values()
            .map(|view| view.editor.read(cx))
            .filter(|editor| editor.is_dirty())
            .filter_map(|editor| {
                let relative = editor.path().strip_prefix(root).ok()?;
                Some(relative.to_string_lossy().replace('\\', "/"))
            })
            .collect()
    }

    /// Rewrites every match in the files searched, after the confirmation.
    pub(super) fn replace_all_confirmed(&mut self, cx: &mut Context<Self>) {
        let Some(code) = &self.menu.code_search else {
            return;
        };
        let (Some(index), Some(replacement)) = (code.latest.clone(), code.replacement(cx)) else {
            return;
        };
        let query = code.text_query();
        let regex = match query.compile() {
            Ok(regex) => regex,
            Err(error) => {
                return self.show_flash(Flash::warning(crate::Error::from(error).to_string()), cx);
            }
        };
        let excluded = Exclusions::matcher(cx, index.root());
        let scope = code.scope.clone();
        let busy = self.busy_files(index.root(), cx);
        self.set_replacing(
            |replacing| {
                replacing.confirming = false;
                replacing.busy = true;
            },
            cx,
        );
        let work = cx.background_executor().spawn(async move {
            let saved = crate::checkpoint::local::checkout(index.root()).and_then(|checkout| {
                crate::checkpoint::direct::create(
                    &checkout,
                    "Before Replace in Files",
                    crate::checkpoint::direct::here,
                )
            });
            let names: Vec<&str> = index
                .files()
                .iter()
                .map(String::as_str)
                .filter(|path| {
                    !excluded.excludes(path)
                        && scope.as_deref().is_none_or(|scope| within(path, scope))
                })
                .collect();
            let done = text_search::replace_all(
                index.root(),
                &names,
                &regex,
                &replacement,
                &busy,
                &AtomicBool::new(false),
            );
            (saved.is_ok(), done)
        });
        cx.spawn(async move |this, cx| {
            let (checkpointed, done) = work.await;
            let _ = this.update(cx, |this, cx| {
                this.set_replacing(|replacing| replacing.busy = false, cx);
                let flash = match done {
                    Err(error) => Flash::warning(crate::Error::from(error).to_string()),
                    Ok(done) if done.skipped.is_empty() && done.failed.is_empty() => {
                        let text = trf(
                            "Replaced {} matches in {} files",
                            &[&done.matches, &done.files],
                        );
                        match checkpointed {
                            true => Flash::success(text),
                            false => Flash::success(text + tr(" (no checkpoint was taken)")),
                        }
                    }
                    Ok(done) => Flash::warning(trf(
                        "Replaced {} matches in {} files; {} with unsaved edits and {} that could not be written were left alone",
                        &[&done.matches, &done.files, &done.skipped.len(), &done.failed.len()],
                    )),
                };
                this.show_flash(flash, cx);
                this.search_text(cx);
            });
        })
        .detach();
    }

    /// Rewrites the matches on listed line `row`.
    pub(super) fn replace_row(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(code) = &self.menu.code_search else {
            return;
        };
        let (Some(target), Some(replacement)) = (code.lines.target(row), code.replacement(cx))
        else {
            return;
        };
        let Some(line) = target.line else {
            return;
        };
        let regex = match code.text_query().compile() {
            Ok(regex) => regex,
            Err(_) => return,
        };
        let busy = self.code_views.values().any(|view| {
            view.editor.read(cx).path() == target.path && view.editor.read(cx).is_dirty()
        });
        if busy {
            return self.show_flash(
                Flash::warning(tr("Save or discard the file's unsaved edits first")),
                cx,
            );
        }
        let work = cx.background_executor().spawn(async move {
            text_search::replace_line(&target.path, line, &regex, &replacement)
        });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = done {
                    this.show_flash(Flash::warning(crate::Error::from(error).to_string()), cx);
                }
                this.search_text(cx);
            });
        })
        .detach();
    }

    /// The replace field's row: the field, Replace All, and its question.
    pub(super) fn render_replace(&self, code: &CodeSearch, cx: &mut Context<Self>) -> Option<Div> {
        let replacing = code.replacing.as_ref()?;
        let theme = &self.theme;
        let button = |id: &'static str, label: &'static str, colour: u32| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex_none()
                .px_2()
                .py_1()
                .rounded(px(crate::config::corners::SMALL))
                .cursor_pointer()
                .text_color(rgb(colour))
                .hover(|button| button.bg(rgb(theme.active)))
                .child(label)
        };
        let row = div().pt(px(8.)).flex().items_center().gap(px(6.));
        let danger = theme.ink(theme.palette[1]);
        Some(match (replacing.busy, replacing.confirming) {
            (true, _) => row.text_color(rgb(theme.muted)).child(tr("Replacing...")),
            (false, true) => row
                .debug_selector(|| "code-search-replace-confirm".into())
                .child(div().flex_1().min_w_0().child(tr(
                    "Replace every match in the files searched? A checkpoint is taken first.",
                )))
                .child(
                    button("code-search-replace-yes", tr("Replace All"), danger)
                        .on_click(cx.listener(|this, _, _, cx| this.replace_all_confirmed(cx))),
                )
                .child(
                    button("code-search-replace-no", tr("Cancel"), theme.muted).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.set_replacing(|replacing| replacing.confirming = false, cx)
                        }),
                    ),
                ),
            (false, false) => row
                .child(div().flex_1().min_w_0().child(replacing.input.clone()))
                .child(
                    button(
                        "code-search-replace-all",
                        tr("Replace All"),
                        theme.foreground,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_replacing(|replacing| replacing.confirming = true, cx);
                    })),
                ),
        })
    }

    /// A listed line as it will read: the match struck out, what replaces
    /// it after.
    pub(super) fn replace_preview(
        &self,
        code: &CodeSearch,
        row: usize,
        cx: &App,
    ) -> Option<StyledText> {
        let replacement = code.replacement(cx)?;
        let hit = code.lines.hits.get(row)?;
        let regex = code.lines.regex.as_ref()?;
        let matched = hit.preview.get(hit.found.clone())?;
        let new = replacement.preview(regex, matched);
        let text = format!(
            "{}{matched}{new}{}",
            &hit.preview[..hit.found.start],
            &hit.preview[hit.found.end..]
        );
        let old = hit.found.clone();
        let added = old.end..old.end + new.len();
        let struck = HighlightStyle {
            color: Some(crate::menu::danger(&self.theme).into()),
            strikethrough: Some(StrikethroughStyle {
                thickness: px(1.),
                color: Some(crate::menu::danger(&self.theme).into()),
            }),
            ..Default::default()
        };
        let inserted = HighlightStyle {
            color: Some(rgb(crate::menu::online(&self.theme)).into()),
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        };
        Some(
            StyledText::new(SharedString::from(text))
                .with_highlights([(old, struck), (added, inserted)]),
        )
    }

    /// The button on the selected line that replaces its matches.
    pub(super) fn row_replace_button(&self, row: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id(("code-search-replace-row", row))
            .debug_selector(move || format!("code-search-replace-row-{row}"))
            .flex_none()
            .px_2()
            .py(px(2.))
            .rounded(px(crate::config::corners::SMALL))
            .cursor_pointer()
            .border_1()
            .border_color(rgb(self.theme.active))
            .hover(|button| button.bg(rgb(self.theme.surface)))
            .child(tr("Replace"))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.replace_row(row, cx);
            }))
    }
}
