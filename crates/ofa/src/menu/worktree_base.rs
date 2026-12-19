// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/menu/worktree_base.rs.
// Changes: an inline searchable list instead of a dropdown, `HEAD` keeps today's ref, no CLI preselection.

//! The new worktree form's "Start from" row: `HEAD` first and chosen by
//! default, then the repository's local branches, newest first, each with its
//! commit's short hash. A picked branch is sent as the full hash shown, so the
//! checkout starts there even if the branch moves or is deleted before Git
//! runs. `HEAD` keeps the ref the form always sent. Nothing is fetched.

use super::{Page, WorkspaceAction, worktree_source::Tab};
use crate::i18n::{tr, trf};
use crate::{
    HerdrWindow,
    repo_items::{self, Bases, Commit, Tip},
    search_input::SearchInput,
};
use gpui::{prelude::*, *};

/// Rows the open list shows before it scrolls.
const VISIBLE_ROWS: usize = 6;

/// One row of the open list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice<'a> {
    Head,
    Branch(&'a Tip),
}

/// The form's base row, its list, and the listing behind it.
pub(crate) struct BasePicker {
    bases: Option<Bases>,
    /// Why the branches could not be listed, said under the row.
    message: Option<String>,
    /// The branch picked, with the commit it showed; `None` is `HEAD`.
    chosen: Option<Tip>,
    /// The branch a linked checkout, created through its main checkout,
    /// starts from: its `HEAD` is that branch, not the main checkout's.
    linked: Option<String>,
    pub(super) open: bool,
    pub(super) search: Entity<SearchInput>,
    /// The search, trimmed and lowercased once.
    query: String,
    /// Indices of the branches the search keeps, in listed order.
    filtered: Vec<usize>,
    pub(super) selected: usize,
    scroll: UniformListScrollHandle,
    /// Dropping the dialog drops the listing, so a late answer has nowhere
    /// to land.
    task: Option<Task<()>>,
    _subscription: Subscription,
}

impl BasePicker {
    fn branches(&self) -> &[Tip] {
        self.bases
            .as_ref()
            .map_or(&[], |bases| bases.branches.as_slice())
    }

    /// The branch `HEAD` names, if any, and its commit, once listed.
    fn head(&self) -> (Option<&str>, Option<&Commit>) {
        match self.linked.as_deref() {
            Some(branch) => (
                Some(branch),
                self.branches()
                    .iter()
                    .find(|tip| tip.name == branch)
                    .map(|tip| &tip.commit),
            ),
            None => {
                let head = self.bases.as_ref().and_then(|bases| bases.head.as_ref());
                (
                    head.map(|tip| tip.name.as_str()),
                    head.map(|tip| &tip.commit),
                )
            }
        }
    }

    fn head_label(&self) -> String {
        match self.head().0 {
            Some(branch) => trf("HEAD ({})", &[&branch]),
            None => "HEAD".to_owned(),
        }
    }

    /// The chosen row's name.
    pub(super) fn label(&self) -> String {
        self.chosen
            .as_ref()
            .map_or_else(|| self.head_label(), |tip| tip.name.clone())
    }

    /// The commit the chosen row shows, once listed.
    fn commit(&self) -> Option<&Commit> {
        match &self.chosen {
            Some(tip) => Some(&tip.commit),
            None => self.head().1,
        }
    }

    /// Whether the list may open: not once the branches could not be listed.
    fn can_open(&self) -> bool {
        self.bases.is_some() || self.message.is_none()
    }

    /// `HEAD` heads the list until a search narrows it to branches.
    fn head_shown(&self) -> bool {
        self.query.is_empty()
    }

    pub(super) fn rows(&self) -> usize {
        usize::from(self.head_shown()) + self.filtered.len()
    }

    pub(super) fn choice(&self, row: usize) -> Option<Choice<'_>> {
        let row = match (self.head_shown(), row) {
            (true, 0) => return Some(Choice::Head),
            (true, row) => row - 1,
            (false, row) => row,
        };
        let index = *self.filtered.get(row)?;
        self.branches().get(index).map(Choice::Branch)
    }

    pub(super) fn filter(&mut self, query: &str) {
        self.query = query.trim().to_lowercase();
        let query = self.query.as_str();
        self.filtered = self
            .branches()
            .iter()
            .enumerate()
            .filter(|(_, tip)| tip.matches(query))
            .map(|(index, _)| index)
            .collect();
        self.selected = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    /// Take a fresh listing. A chosen branch shows, and creates from, its new
    /// commit; one that is gone keeps the commit it showed. A failed reread
    /// keeps the listing already shown.
    pub(super) fn listed(&mut self, result: crate::Result<Bases>) {
        match result {
            Ok(bases) => {
                if let Some(chosen) = &mut self.chosen
                    && let Some(tip) = bases.branches.iter().find(|tip| tip.name == chosen.name)
                {
                    chosen.commit = tip.commit.clone();
                }
                self.bases = Some(bases);
                self.message = None;
                let query = self.query.clone();
                self.filter(&query);
            }
            Err(error) => {
                if self.bases.is_none() {
                    self.message = Some(error.to_string());
                }
            }
        }
    }

    pub(super) fn choose(&mut self, row: usize) {
        self.chosen = match self.choice(row) {
            Some(Choice::Head) => None,
            Some(Choice::Branch(tip)) => Some(tip.clone()),
            None => return,
        };
        self.open = false;
    }
}

impl HerdrWindow {
    /// A closed base row for the dialog being opened, `HEAD` chosen.
    pub(super) fn new_base_picker(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> BasePicker {
        let search = cx.new(SearchInput::new);
        search.update(cx, |input, cx| {
            input.set_placeholder(tr("Search branches..."), cx);
            input.set_appearance(self.config.ui.clone(), self.theme.clone(), cx);
        });
        let subscription = cx.subscribe_in(
            &search,
            window,
            |this, search, _: &crate::search_input::Changed, _, cx| {
                let text = search.read(cx).text().to_owned();
                if let Some(source) = &mut this.menu.worktree {
                    source.base.filter(&text);
                    cx.notify();
                }
            },
        );
        BasePicker {
            bases: None,
            message: None,
            chosen: None,
            linked: self
                .menu
                .target
                .as_ref()
                .and_then(|target| target.base.clone()),
            open: false,
            search,
            query: String::new(),
            filtered: Vec::new(),
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            task: None,
            _subscription: subscription,
        }
    }

    /// Read the bases off the UI thread. Like the branch listing, only the
    /// owned local daemon's repository can be read; elsewhere the row says
    /// why and `HEAD` stays chosen.
    pub(super) fn list_worktree_bases(&mut self, cx: &mut Context<Self>) {
        let input = self.local_repository_input();
        let Some(source) = &mut self.menu.worktree else {
            return;
        };
        let input = match input {
            Ok(input) => input,
            // A listing already shown stays, as a failed reread keeps it.
            Err(_) if source.base.bases.is_some() => return,
            Err(error) => {
                source.base.message = Some(match error {
                    crate::Error::PrUntrustedEndpoint => trf(
                        "Branches are listed only for this machine's own daemon, so the worktree starts from {}.",
                        &[&source.base.label()],
                    ),
                    error => error.to_string(),
                });
                return;
            }
        };
        let work = cx
            .background_executor()
            .spawn(async move { repo_items::list_bases(&input, &|| false) });
        source.base.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(source) = &mut this.menu.worktree {
                    source.base.listed(result);
                    cx.notify();
                }
            });
        }));
    }

    /// Whether the list's search has the keyboard.
    pub(crate) fn worktree_base_focused(&self, window: &Window, cx: &App) -> bool {
        self.menu.page == Some(Page::Dialog(WorkspaceAction::NewWorktree))
            && self.menu.worktree.as_ref().is_some_and(|source| {
                source.base.open && source.base.search.read(cx).focus.is_focused(window)
            })
    }

    /// The full commit a creation from the branch form starts at, when a
    /// branch was picked. `HEAD` and a listing tab's rows keep their own base.
    pub(in crate::menu) fn form_base(&self) -> Option<String> {
        let source = self
            .menu
            .worktree
            .as_ref()
            .filter(|source| source.tab == Tab::New)?;
        let tip = source.base.chosen.as_ref()?;
        Some(tip.commit.as_str().to_owned())
    }

    /// The base the form names, for the line saying where it creates.
    pub(in crate::menu) fn form_base_label(&self) -> Option<String> {
        Some(self.menu.worktree.as_ref()?.base.label())
    }

    /// Open the list, reading the branches again so the hashes are current,
    /// or close it.
    fn toggle_worktree_base(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.creation.is_some() || self.dispatch_job.is_some() {
            return;
        }
        let Some(picker) = self.menu.worktree.as_mut().map(|source| &mut source.base) else {
            return;
        };
        if picker.open {
            self.close_worktree_base(window, cx);
            return;
        }
        if !picker.can_open() {
            return;
        }
        picker.open = true;
        picker.filter("");
        let search = picker.search.clone();
        search.update(cx, |input, cx| input.clear(cx));
        window.focus(&search.read(cx).focus.clone(), cx);
        self.list_worktree_bases(cx);
        cx.notify();
    }

    /// Close the list, giving the keyboard back to the branch draft.
    fn close_worktree_base(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(source) = &mut self.menu.worktree {
            source.base.open = false;
        }
        window.focus(&self.menu.focus, cx);
        cx.notify();
    }

    fn choose_worktree_base(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        // A list left open across Create must not relabel the running creation.
        if self.menu.creation.is_some() || self.dispatch_job.is_some() {
            return;
        }
        if let Some(source) = &mut self.menu.worktree {
            source.base.choose(row);
            if !source.base.open {
                window.focus(&self.menu.focus, cx);
            }
            cx.notify();
        }
    }

    /// Keys while the list's search has focus: the arrows move, Enter picks,
    /// Escape closes the list rather than the dialog. Reports whether the key
    /// was consumed; the search edits itself with the rest.
    pub(super) fn worktree_base_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(picker) = self.menu.worktree.as_mut().map(|source| &mut source.base) else {
            return false;
        };
        if picker.search.read(cx).is_composing() {
            return false;
        }
        let rows = picker.rows();
        match event.keystroke.key.as_str() {
            "up" | "down" if rows > 0 => {
                picker.selected = match event.keystroke.key.as_str() {
                    "up" => (picker.selected + rows - 1) % rows,
                    _ => (picker.selected + 1) % rows,
                };
                picker
                    .scroll
                    .scroll_to_item(picker.selected, ScrollStrategy::Top);
                cx.notify();
                true
            }
            "up" | "down" => true,
            "enter" => {
                let selected = picker.selected;
                self.choose_worktree_base(selected, window, cx);
                true
            }
            "escape" => {
                self.close_worktree_base(window, cx);
                true
            }
            _ => false,
        }
    }

    /// The row's button, the open list under it, and why it cannot open.
    pub(in crate::menu) fn render_worktree_base(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(picker) = self.menu.worktree.as_ref().map(|source| &source.base) else {
            return div().into_any_element();
        };
        let theme = &self.theme;
        let line = self.config.ui.line_height();
        // A row that says why it cannot list shows no hover to click.
        let enabled =
            self.menu.creation.is_none() && self.dispatch_job.is_none() && picker.can_open();
        let button = div()
            .id("worktree-base")
            .debug_selector(|| "worktree-base".into())
            .flex()
            .items_center()
            .gap(px(8.))
            .w_full()
            .h(px(line + 10.))
            .px(px(6.))
            .rounded(px(crate::config::corners::control()))
            .border_1()
            .border_color(rgb(if picker.open {
                theme.foreground
            } else {
                theme.active
            }))
            .child(div().flex_1().min_w_0().truncate().child(picker.label()))
            .children(picker.commit().map(|commit| {
                div()
                    .flex_none()
                    .font_family(self.config.terminal.family.clone())
                    .text_color(rgb(theme.muted))
                    .child(commit.short().to_owned())
            }))
            .when(enabled, |button| {
                button
                    .cursor_pointer()
                    .hover(|button| button.bg(rgb(theme.active)))
                    .on_click(cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.toggle_worktree_base(window, cx);
                    }))
            });
        let rows = picker.rows();
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(button)
            .when(picker.open, |column| {
                column
                    .child(
                        div()
                            .debug_selector(|| "worktree-base-search".into())
                            .child(picker.search.clone()),
                    )
                    .when(rows == 0, |column| {
                        column.child(
                            div()
                                .debug_selector(|| "worktree-base-empty".into())
                                .h(px(line + 10.))
                                .px(px(6.))
                                .flex()
                                .items_center()
                                .text_color(rgb(theme.subtext()))
                                .child(tr("No matching branches.")),
                        )
                    })
                    .when(rows > 0, |column| {
                        column.child(
                            uniform_list(
                                "worktree-base-rows",
                                rows,
                                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                    range.map(|row| this.render_base_row(row, cx)).collect()
                                }),
                            )
                            .track_scroll(&picker.scroll)
                            .h(px((line + 10.) * rows.min(VISIBLE_ROWS) as f32)),
                        )
                    })
            })
            .children(picker.message.clone().map(|message| {
                div()
                    .debug_selector(|| "worktree-base-note".into())
                    .text_color(rgb(theme.subtext()))
                    .child(message)
            }))
            .into_any_element()
    }

    fn render_base_row(&self, row: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(picker) = self.menu.worktree.as_ref().map(|source| &source.base) else {
            return div().into_any_element();
        };
        let Some(choice) = picker.choice(row) else {
            return div().into_any_element();
        };
        let theme = &self.theme;
        let (label, commit) = match choice {
            Choice::Head => (picker.head_label(), picker.head().1),
            Choice::Branch(tip) => (tip.name.clone(), Some(&tip.commit)),
        };
        div()
            .id(("worktree-base-row", row))
            .debug_selector(move || format!("worktree-base-row-{row}"))
            .flex()
            .items_center()
            .gap(px(8.))
            .w_full()
            .h(px(self.config.ui.line_height() + 10.))
            .px(px(6.))
            .cursor_pointer()
            .when(row == picker.selected, |line| line.bg(rgb(theme.active)))
            .hover(|line| line.bg(rgb(theme.active)))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .children(commit.map(|commit| {
                div()
                    .flex_none()
                    .font_family(self.config.terminal.family.clone())
                    .text_color(rgb(theme.muted))
                    .child(commit.short().to_owned())
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.choose_worktree_base(row, window, cx);
            }))
            .into_any_element()
    }
}
