//! The review's Git pickers, opened from its header: Compare lists the
//! checkout's branches, remote branches and tags to compare the working
//! tree with, and History its recent commits, of one file or all, to show
//! one commit's own changes. Both read Git off the UI thread when they
//! open; typing filters what they listed, and Enter on text nothing
//! matches takes it as a revision, such as a commit hash or `HEAD~3`.
use super::Scope;
use crate::{
    HerdrWindow,
    browser::TabId,
    fonts::StyledFont,
    i18n::{tr, trf},
    review::diff::{
        Revision,
        history::{self, Commit, Ref, RefKind},
    },
    search_input::{self, SearchInput},
    window::Flash,
};
use gpui::{prelude::*, *};

const WIDTH: f32 = 480.;
const MAX_HEIGHT: f32 = 420.;
const ROW_HEIGHT: f32 = 24.;

/// Which picker is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Compare,
    History,
}

/// What the picker listed.
#[derive(Debug, Default)]
pub(super) enum Rows {
    #[default]
    Loading,
    Refs(Vec<Ref>),
    Commits(Vec<Commit>),
    Failed(String),
}

pub(crate) struct Picker {
    pub(super) kind: Kind,
    /// The file whose history is listed; all files when `None`.
    path: Option<String>,
    filter: Entity<SearchInput>,
    pub(super) rows: Rows,
    /// The highlighted row, among those the filter leaves.
    selected: usize,
    _changed: Subscription,
}

/// The rows of `texts` that hold every word of `query`, ignoring case, in
/// their order.
pub(super) fn matching<'a>(texts: impl IntoIterator<Item = &'a str>, query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    texts
        .into_iter()
        .enumerate()
        .filter(|(_, text)| {
            let text = text.to_lowercase();
            words.iter().all(|word| text.contains(word.as_str()))
        })
        .map(|(index, _)| index)
        .collect()
}

impl Picker {
    /// What each listed row is filtered by.
    fn texts(&self) -> Vec<String> {
        match &self.rows {
            Rows::Refs(refs) => refs
                .iter()
                .map(|found| format!("{} {} {}", found.name, found.short, found.subject))
                .collect(),
            Rows::Commits(commits) => commits
                .iter()
                .map(|commit| format!("{} {} {}", commit.short, commit.subject, commit.author))
                .collect(),
            Rows::Loading | Rows::Failed(_) => Vec::new(),
        }
    }

    fn shown(&self, cx: &App) -> Vec<usize> {
        let texts = self.texts();
        matching(
            texts.iter().map(String::as_str),
            self.filter.read(cx).text(),
        )
    }

    /// The scope row `index` of the listing stands for.
    fn scope_of(&self, index: usize) -> Option<Scope> {
        let revision = match &self.rows {
            Rows::Refs(refs) => &refs.get(index)?.name,
            Rows::Commits(commits) => &commits.get(index)?.hash,
            Rows::Loading | Rows::Failed(_) => return None,
        };
        let revision = Revision::parse(revision).ok()?;
        Some(match self.kind {
            Kind::Compare => Scope::Against(revision),
            Kind::History => Scope::Commit(revision),
        })
    }
}

impl HerdrWindow {
    /// Opens `kind`'s picker on review `id`, of `path` alone for a history,
    /// and lists what it offers in the background.
    pub(crate) fn open_git_picker(
        &mut self,
        id: TabId,
        kind: Kind,
        path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(input) = self.reviews.get(&id).map(|review| review.checkout.clone()) else {
            return;
        };
        let (ui, theme) = (self.config.ui.clone(), self.theme.clone());
        let placeholder = match kind {
            Kind::Compare => tr("Branch, tag or commit\u{2026}"),
            Kind::History => tr("Filter commits, or a revision\u{2026}"),
        };
        let filter = cx.new(|cx| {
            let mut input = SearchInput::new(cx);
            input.set_placeholder(placeholder, cx);
            input.set_appearance(ui, theme, cx);
            input
        });
        let changed = cx.subscribe(&filter, move |this, _, _: &search_input::Changed, cx| {
            if let Some(picker) = this.git_picker_mut(id) {
                picker.selected = 0;
            }
            cx.notify();
        });
        window.focus(&filter.read(cx).focus.clone(), cx);
        let listed = path.clone();
        let read = cx.background_executor().spawn(async move {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
            let checkout = crate::pull_request::local_checkout(&input, deadline, &|| false)?;
            match kind {
                Kind::Compare => history::refs(&checkout).map(Rows::Refs),
                Kind::History => history::log(&checkout, listed.as_deref()).map(Rows::Commits),
            }
        });
        let Some(review) = self.reviews.get_mut(&id) else {
            return;
        };
        review.git_picker = Some(Picker {
            kind,
            path,
            filter: filter.clone(),
            rows: Rows::Loading,
            selected: 0,
            _changed: changed,
        });
        cx.spawn(async move |this, cx| {
            let rows = read.await;
            let _ = this.update(cx, |this, cx| {
                let Some(picker) = this.git_picker_mut(id) else {
                    return;
                };
                // A picker opened again since has its own listing coming.
                if picker.filter != filter {
                    return;
                }
                picker.rows = rows.unwrap_or_else(|error| Rows::Failed(error.to_string()));
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Opens the focused checkout's review with the history of `path`,
    /// relative to it, to pick a commit from.
    pub(crate) fn open_review_history(
        &mut self,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.open_review_tab(window, cx) {
            self.open_git_picker(id, Kind::History, Some(path.to_owned()), window, cx);
        }
    }

    fn git_picker_mut(&mut self, id: TabId) -> Option<&mut Picker> {
        self.reviews.get_mut(&id)?.git_picker.as_mut()
    }

    pub(crate) fn close_git_picker(
        &mut self,
        id: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(review) = self.reviews.get_mut(&id)
            && review.git_picker.take().is_some()
        {
            window.focus(&review.focus, cx);
            cx.notify();
        }
    }

    /// Shows what row `row` of the filtered rows stands for, or, with no row
    /// left, the revision typed.
    fn choose_git_row(
        &mut self,
        id: TabId,
        row: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picker) = self
            .reviews
            .get(&id)
            .and_then(|review| review.git_picker.as_ref())
        else {
            return;
        };
        let shown = picker.shown(cx);
        let path = picker.path.clone();
        let scope = match row.and_then(|row| shown.get(row)) {
            Some(&index) => picker.scope_of(index),
            None => {
                let typed = picker.filter.read(cx).text().to_owned();
                match Revision::parse(&typed) {
                    Ok(revision) => Some(match picker.kind {
                        Kind::Compare => Scope::Against(revision),
                        Kind::History => Scope::Commit(revision),
                    }),
                    Err(error) => {
                        let error = crate::Error::from(error);
                        return self.show_flash(Flash::warning(error.to_string()), cx);
                    }
                }
            }
        };
        let Some(scope) = scope else {
            return;
        };
        self.close_git_picker(id, window, cx);
        if let (Some(path), Some(review)) = (path, self.reviews.get_mut(&id)) {
            review.restore = Some(super::Anchor::File { path });
        }
        self.set_review_scope(id, scope, cx);
    }

    fn git_picker_key(
        &mut self,
        id: TabId,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picker) = self
            .reviews
            .get(&id)
            .and_then(|review| review.git_picker.as_ref())
        else {
            return;
        };
        let (count, selected) = (picker.shown(cx).len(), picker.selected);
        match event.keystroke.key.as_str() {
            "escape" => self.close_git_picker(id, window, cx),
            "enter" => self.choose_git_row(id, (count > 0).then_some(selected), window, cx),
            "up" | "down" => {
                let next = match event.keystroke.key.as_str() {
                    "up" => selected.saturating_sub(1),
                    _ => (selected + 1).min(count.saturating_sub(1)),
                };
                if let Some(picker) = self.git_picker_mut(id) {
                    picker.selected = next;
                }
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The open picker, over the diff under the header.
    pub(super) fn render_git_picker(
        &self,
        id: TabId,
        review: &super::Review,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let picker = review.git_picker.as_ref()?;
        let theme = &self.theme;
        let title = match (picker.kind, &picker.path) {
            (Kind::Compare, _) => tr("Compare the working tree with").to_owned(),
            (Kind::History, Some(path)) => trf("History of {}", &[path]),
            (Kind::History, None) => tr("History").to_owned(),
        };
        let shown = picker.shown(cx);
        let now = chrono::Utc::now().timestamp();
        let message = |text: String| {
            div()
                .debug_selector(|| "review-git-picker-message".into())
                .p_2()
                .text_color(rgb(theme.muted))
                .child(text)
        };
        let mut list = div()
            .id("review-git-picker-rows")
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .max_h(px(MAX_HEIGHT - 80.));
        match &picker.rows {
            Rows::Loading => list = list.child(message(tr("Reading Git\u{2026}").into())),
            Rows::Failed(error) => list = list.child(message(error.clone())),
            _ if shown.is_empty() => {
                list = list.child(message(
                    tr("Nothing matches; Enter takes the text as a revision").into(),
                ));
            }
            rows => {
                for (row, &index) in shown.iter().enumerate() {
                    let (lead, text, trail) = match rows {
                        Rows::Refs(refs) => {
                            let found = &refs[index];
                            let kind = match found.kind {
                                RefKind::Branch => tr("branch"),
                                RefKind::Remote => tr("remote"),
                                RefKind::Tag => tr("tag"),
                            };
                            (found.name.clone(), found.subject.clone(), kind.to_owned())
                        }
                        Rows::Commits(commits) => {
                            let commit = &commits[index];
                            (
                                commit.short.clone(),
                                commit.subject.clone(),
                                format!(
                                    "{} \u{b7} {}",
                                    commit.author,
                                    crate::checkpoint::age(commit.time, now)
                                ),
                            )
                        }
                        Rows::Loading | Rows::Failed(_) => continue,
                    };
                    let selector = format!("review-git-row-{row}");
                    list = list.child(
                        div()
                            .id(SharedString::from(selector.clone()))
                            .debug_selector(move || selector.clone())
                            .h(px(ROW_HEIGHT))
                            .flex_none()
                            .px_2()
                            .flex()
                            .items_center()
                            .gap_2()
                            .rounded(px(crate::config::corners::small()))
                            .cursor_pointer()
                            .when(row == picker.selected, |item| item.bg(rgb(theme.active)))
                            .hover(|item| item.bg(rgb(theme.active)))
                            .child(
                                div()
                                    .flex_none()
                                    .max_w(px(180.))
                                    .truncate()
                                    .text_font(&self.config.terminal)
                                    .text_color(rgb(theme.ink(theme.palette[4])))
                                    .child(lead),
                            )
                            .child(div().flex_1().min_w_0().truncate().child(text))
                            .child(
                                div()
                                    .flex_none()
                                    .max_w(px(160.))
                                    .truncate()
                                    .text_color(rgb(theme.muted))
                                    .child(trail),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.choose_git_row(id, Some(row), window, cx);
                            })),
                    );
                }
            }
        }
        Some(
            div()
                .debug_selector(|| "review-git-picker".into())
                .absolute()
                .top(px(40.))
                .left(px(12.))
                .w(px(WIDTH))
                .max_w(relative(0.9))
                .p_2()
                .flex()
                .flex_col()
                .gap_1()
                .rounded(px(crate::config::corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.surface))
                .text_color(rgb(theme.foreground))
                .text_font(&self.config.ui)
                .text_size(px(self.config.ui.size))
                .shadow_lg()
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    this.git_picker_key(id, event, window, cx);
                }))
                .on_mouse_down_out(cx.listener(move |this, _, window, cx| {
                    this.close_git_picker(id, window, cx);
                }))
                .child(
                    div()
                        .px_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(title),
                )
                .child(picker.filter.clone())
                .child(list),
        )
    }
}
