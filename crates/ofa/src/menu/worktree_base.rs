//! Searchable base-branch picker inside the New Worktree dialog (`Start from:`).

use super::workspace::WorkspaceTarget;
use crate::{
    HerdrWindow,
    i18n::tr,
    repo_items::{self, BaseBranch},
    search_input::SearchInput,
};
use gpui::{prelude::*, *};

const MAX_SHOWN: usize = 40;

pub(crate) struct BasePicker {
    pub(super) open: bool,
    pub(super) loading: bool,
    pub(super) listed: bool,
    pub(super) bases: Vec<BaseBranch>,
    pub(super) filtered: Vec<usize>,
    pub(super) message: Option<String>,
    pub(super) search: Entity<SearchInput>,
    query: String,
    _subscription: Subscription,
    task: Option<Task<()>>,
}

impl BasePicker {
    pub(super) fn filter(&mut self, query: &str) {
        self.query = query.trim().to_lowercase();
        self.filtered = self
            .bases
            .iter()
            .enumerate()
            .filter(|(_, branch)| self.query.is_empty() || branch.matches(&self.query))
            .map(|(index, _)| index)
            .collect();
    }
}

impl HerdrWindow {
    pub(super) fn init_worktree_base(
        &mut self,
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
                let query = search.read(cx).text().to_owned();
                if let Some(picker) = &mut this.menu.worktree_base {
                    picker.filter(&query);
                    cx.notify();
                }
            },
        );
        BasePicker {
            open: false,
            loading: false,
            listed: false,
            bases: Vec::new(),
            filtered: Vec::new(),
            message: None,
            search,
            query: String::new(),
            _subscription: subscription,
            task: None,
        }
    }

    pub(super) fn toggle_worktree_base(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let should_load = {
            let Some(picker) = &mut self.menu.worktree_base else {
                return;
            };
            picker.open = !picker.open;
            if picker.open {
                let focus = picker.search.read(cx).focus.clone();
                window.focus(&focus, cx);
            }
            picker.open && !picker.listed && !picker.loading
        };
        if should_load {
            self.load_worktree_bases(cx);
        }
        cx.notify();
    }

    fn load_worktree_bases(&mut self, cx: &mut Context<Self>) {
        let input = self.local_repository_input();
        let Some(picker) = &mut self.menu.worktree_base else {
            return;
        };
        let input = match input {
            Ok(input) => input,
            Err(error) => {
                picker.message = Some(error.to_string());
                return;
            }
        };
        let work = cx
            .background_executor()
            .spawn(async move { repo_items::list_bases(&input, &|| false) });
        picker.loading = true;
        picker.message = None;
        picker.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(picker) = &mut this.menu.worktree_base else {
                    return;
                };
                picker.loading = false;
                match result {
                    Ok(bases) => {
                        picker.bases = bases;
                        picker.listed = true;
                        let query = picker.query.clone();
                        picker.filter(&query);
                    }
                    Err(error) => picker.message = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn choose_worktree_base(
        &mut self,
        base: Option<BaseBranch>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(target) = &mut self.menu.target {
            match base {
                Some(branch) => {
                    target.base = Some(branch.name);
                    target.base_hash = Some(branch.hash);
                }
                None => {
                    target.base = None;
                    target.base_hash = None;
                }
            }
        }
        if let Some(picker) = &mut self.menu.worktree_base {
            picker.open = false;
        }
        window.focus(&self.menu.focus, cx);
        cx.notify();
    }

    pub(super) fn render_worktree_base(
        &self,
        target: &WorkspaceTarget,
        row: &dyn Fn(&'static str, AnyElement) -> Div,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let Some(picker) = &self.menu.worktree_base else {
            return div();
        };
        let current = match (&target.base, &target.base_hash) {
            (Some(name), Some(hash)) => format!("{name} ({})", &hash[..7.min(hash.len())]),
            (Some(name), None) => name.clone(),
            (None, _) => "HEAD".to_owned(),
        };
        let button = div()
            .id("worktree-base-toggle")
            .debug_selector(|| "worktree-base-toggle".into())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .px(px(10.))
            .py(px(5.))
            .rounded(px(crate::config::corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.background))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(theme.active)))
            .child(div().truncate().child(current))
            .child(
                svg()
                    .path(if picker.open {
                        "icons/chevron-up.svg"
                    } else {
                        "icons/chevron-down.svg"
                    })
                    .size(px(12.))
                    .text_color(crate::icons::tint_rgba(
                        "icons/chevron-down.svg",
                        rgb(theme.muted),
                    )),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.toggle_worktree_base(window, cx);
            }));

        let mut box_div = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(row(tr("Start from"), button.into_any_element()));

        if !picker.open {
            return box_div;
        }

        let mut list = div()
            .id("worktree-base-list")
            .debug_selector(|| "worktree-base-list".into())
            .flex()
            .flex_col()
            .gap(px(2.))
            .max_h(px(150.))
            .overflow_y_scroll()
            .rounded(px(crate::config::corners::control()))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.background))
            .p(px(4.));

        list = list.child(
            div()
                .id("worktree-base-head")
                .debug_selector(|| "worktree-base-head".into())
                .px(px(8.))
                .py(px(4.))
                .rounded(px(crate::config::corners::control()))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme.active)))
                .child("HEAD")
                .on_click(cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.choose_worktree_base(None, window, cx);
                })),
        );

        if picker.loading {
            list = list.child(
                div()
                    .px(px(8.))
                    .py(px(4.))
                    .text_color(rgb(theme.muted))
                    .child(tr("Loading...")),
            );
        } else if let Some(msg) = &picker.message {
            list = list.child(
                div()
                    .px(px(8.))
                    .py(px(4.))
                    .text_color(rgb(theme.muted))
                    .child(msg.clone()),
            );
        } else if picker.filtered.is_empty() && picker.listed {
            list = list.child(
                div()
                    .px(px(8.))
                    .py(px(4.))
                    .text_color(rgb(theme.muted))
                    .child(tr("No matching branches.")),
            );
        } else {
            for (row_idx, &idx) in picker.filtered.iter().take(MAX_SHOWN).enumerate() {
                if let Some(branch) = picker.bases.get(idx) {
                    let chosen = branch.clone();
                    let name = branch.name.clone();
                    let short = branch.short_hash().to_owned();
                    list = list.child(
                        div()
                            .id(("worktree-base-row", row_idx))
                            .debug_selector(move || format!("worktree-base-row-{row_idx}"))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(crate::config::corners::control()))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(theme.active)))
                            .child(div().min_w_0().truncate().child(name))
                            .child(div().text_color(rgb(theme.muted)).child(short))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.choose_worktree_base(Some(chosen.clone()), window, cx);
                            })),
                    );
                }
            }
        }

        box_div = box_div
            .child(
                div()
                    .pl(px(self.config.ui.size * 4.5 + 10.))
                    .child(picker.search.clone()),
            )
            .child(div().pl(px(self.config.ui.size * 4.5 + 10.)).child(list));
        box_div
    }
}
