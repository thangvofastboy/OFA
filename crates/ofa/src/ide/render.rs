//! The IDE mode's file tree panel, drawn where the sidebar is. Rows are
//! inset neutral pills: the open file on the chosen shade with its label
//! at full brightness, a hovered row on the half shade below it, so what is
//! chosen never reads as merely pointed at and the accent stays off the
//! chrome. Icons keep two sizes, the chevrons' and the files'.
use super::{
    Listing,
    explorer::{Row, RowKind},
    file_kind::{self, Hue},
    naming::Ask,
};
use crate::{HerdrWindow, controls::Command, fonts::StyledFont, project_files::Change};
use gpui::{prelude::*, *};

/// How far each level of the tree is indented.
const INDENT: f32 = 12.;
const ROW_HEIGHT: f32 = 24.;
const HEADER_HEIGHT: f32 = 32.;
/// A chevron's size.
const ICON: f32 = 12.;
/// A file or folder icon's, and the header buttons'.
const FILE_ICON: f32 = 14.;
/// How far a row's pill stands in from the panel's sides.
const INSET: f32 = 4.;
/// A header button's square.
const BUTTON: f32 = 24.;

impl HerdrWindow {
    /// The colour of a change's mark, as the review tints it.
    fn change_colour(&self, change: Change) -> u32 {
        let palette = |index: usize| self.theme.ink(self.theme.palette[index]);
        match change {
            Change::Modified => palette(3),
            Change::Added => palette(2),
            Change::Deleted | Change::Conflicted => palette(1),
            Change::Renamed => palette(5),
            Change::Untracked => palette(4),
        }
    }

    /// A row's icon colour: folders in the palette's blue and files in their
    /// kind's hue, or all quiet with `colorful_icons` off.
    pub(super) fn tree_icon_colour(&self, row: &Row) -> u32 {
        match row.kind {
            RowKind::Folder { .. } => self.hue_colour(Some(Hue::Blue)),
            RowKind::File(_) => self.file_icon_colour(&row.name),
        }
    }

    /// The icon colour of a file named `name`, wherever it is shown.
    pub(crate) fn file_icon_colour(&self, name: &str) -> u32 {
        self.hue_colour(file_kind::hue(name))
    }

    fn hue_colour(&self, hue: Option<Hue>) -> u32 {
        if let Some(tone) = crate::icons::picture() {
            return tone;
        }
        match hue.filter(|_| self.config.colorful_icons) {
            Some(hue) => self.theme.ink(self.theme.palette[hue as usize]),
            None => self.theme.muted,
        }
    }

    fn tree_row(&self, row: &Row, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let path = row.path.clone();
        let selected = self.ide.selected.as_deref() == Some(row.path.as_str());
        let (chevron, icon, mark, changed) = match row.kind {
            RowKind::Folder { open, changed } => (
                Some(if open {
                    "icons/chevron-down.svg"
                } else {
                    "icons/chevron-right.svg"
                }),
                if open {
                    "icons/folder-open.svg"
                } else {
                    "icons/folder.svg"
                },
                None,
                changed,
            ),
            RowKind::File(change) => (None, "icons/file.svg", change, change.is_some()),
        };
        // An excluded row is quiet, as an IDE greys an excluded folder.
        let excluded = self.ide.excluded.excludes(&row.path);
        let text = if excluded {
            theme.muted
        } else if changed {
            mark.map_or(theme.foreground, |change| self.change_colour(change))
        } else {
            theme.foreground
        };
        let folder = matches!(row.kind, RowKind::Folder { .. });
        let selector = format!("ide-tree-{}", row.path);
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector.clone())
            .h(px(ROW_HEIGHT))
            .mx(px(INSET))
            .pl(px(8. - INSET + INDENT * row.depth as f32))
            .pr(px(8. - INSET))
            .flex()
            .items_center()
            .gap(px(6.))
            .relative()
            .rounded(px(crate::config::corners::small()))
            .cursor_pointer()
            .when(selected, |row| row.bg(rgb(theme.active)))
            .when(!selected, |row| row.hover(|row| row.bg(rgb(theme.hover()))))
            // A guide under each folder the row is in, through its chevron's
            // middle, as an IDE draws the tree's nesting.
            .children((0..row.depth).map(|level| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(8. - INSET + INDENT * level as f32 + ICON / 2.))
                    .w(px(1.))
                    .bg(rgb(theme.active))
            }))
            // Files keep the chevron's room empty, so their icons line up
            // under their folder's.
            .child(
                div()
                    .size(px(ICON))
                    .flex_none()
                    .children(chevron.map(|chevron| {
                        svg()
                            .path(chevron)
                            .size(px(ICON))
                            .text_color(rgb(theme.muted))
                    })),
            )
            .child(
                svg()
                    .path(icon)
                    .size(px(FILE_ICON))
                    .flex_none()
                    .text_color(rgb(self.tree_icon_colour(row))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(text))
                    .child(row.name.clone()),
            )
            .children(
                mark.filter(|_| self.ide.changed_only)
                    .map(|_| self.stage_button(&row.path, cx)),
            )
            .children(mark.map(|_| self.tree_diff_button(&row.path, cx)))
            .children(mark.map(|change| {
                div()
                    .flex_none()
                    .text_color(rgb(self.change_colour(change)))
                    .child(change.mark())
            }))
            .tooltip(self.last_commit_hint(&row.path))
            .on_hover({
                let path = path.clone();
                cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.want_last_commit(&path, cx);
                    }
                })
            })
            .on_mouse_down(MouseButton::Right, {
                let path = path.clone();
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_tree_menu(path.clone(), folder, event.position, cx);
                })
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                if folder {
                    this.toggle_tree_folder(&path, cx);
                } else {
                    this.open_from_tree(&path, window, cx);
                }
            }))
    }

    /// The button on a changed file's row that opens the review at its
    /// changes.
    fn tree_diff_button(&self, path: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let selector = format!("ide-tree-diff-{path}");
        let path = path.to_owned();
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector.clone())
            .flex_none()
            .size(px(18.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(crate::config::corners::small()))
            .cursor_pointer()
            .hover(|button| button.bg(rgb(self.theme.surface)))
            .tooltip(self.hint(crate::i18n::tr("Show changes")))
            .child(
                svg()
                    .path("icons/diff-unified.svg")
                    .size(px(ICON))
                    .text_color(rgb(self.theme.muted)),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.open_review_at(&path, window, cx);
            }))
    }

    fn tree_header(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let name = self
            .ide
            .root
            .as_deref()
            .and_then(|root| root.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| crate::i18n::tr("Explorer").to_owned());
        let button = |icon: &'static str, selector: &'static str| {
            div()
                .id(selector)
                .debug_selector(move || selector.into())
                .flex_none()
                .size(px(BUTTON))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(crate::config::corners::small()))
                .cursor_pointer()
                .hover(|button| button.bg(rgb(theme.active)))
                .child(
                    svg()
                        .path(icon)
                        .size(px(FILE_ICON))
                        .text_color(rgb(theme.muted)),
                )
        };
        div()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .pl(px(8.))
            .pr(px(6.))
            .flex()
            .items_center()
            .gap(px(2.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .child(
                div()
                    .id("ide-project")
                    .debug_selector(|| "ide-project".into())
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .px(px(4.))
                    .py(px(2.))
                    .rounded(px(crate::config::corners::small()))
                    .cursor_pointer()
                    .hover(|project| project.bg(rgb(theme.active)))
                    .tooltip(self.hint(crate::i18n::tr("Switch project")))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme.foreground))
                            .child(name),
                    )
                    .child(
                        svg()
                            .path("icons/chevron-down.svg")
                            .size(px(10.))
                            .flex_none()
                            .text_color(rgb(theme.muted)),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_project_picker(cx))),
            )
            .child(
                button("icons/search.svg", "ide-find")
                    .tooltip(self.hint(crate::i18n::tr("Find in Project")))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_code_search(crate::code_search::Mode::Text, window, cx);
                    })),
            )
            .child(
                button("icons/plus.svg", "ide-new-file")
                    .tooltip(self.hint(crate::i18n::tr("New File")))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let ask = Ask::Create {
                            dir: String::new(),
                            folder: false,
                        };
                        this.begin_naming(ask, window, cx);
                    })),
            )
            .child(
                button("icons/folder.svg", "ide-new-folder")
                    .tooltip(self.hint(crate::i18n::tr("New Folder")))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let ask = Ask::Create {
                            dir: String::new(),
                            folder: true,
                        };
                        this.begin_naming(ask, window, cx);
                    })),
            )
            .child(
                button("icons/play.svg", "ide-run-task")
                    .tooltip(self.hint(crate::i18n::tr("Run Task")))
                    .on_click(cx.listener(|this, _, _, cx| this.open_task_list(cx))),
            )
            .child({
                let on = self.ide.changed_only;
                button("icons/diff-unified.svg", "ide-changed-only")
                    .when(on, |button| button.bg(rgb(theme.active)))
                    .tooltip(self.hint(match on {
                        true => crate::i18n::tr("Show All Files"),
                        false => crate::i18n::tr("Show Changed Files Only"),
                    }))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_changed_only(cx)))
            })
            .when(self.ide_on(), |header| {
                header.child({
                    let next = self.config.code.terminal.next();
                    button("icons/split.svg", "ide-terminal-side")
                        .tooltip(self.hint(crate::i18n::trf(
                            "Move the terminal: {}",
                            &[&crate::i18n::tr(next.label())],
                        )))
                        .on_click(cx.listener(|this, _, _, cx| this.move_ide_terminal(cx)))
                })
            })
            .child(
                button("icons/refresh.svg", "ide-tree-refresh")
                    .tooltip(self.hint(crate::i18n::tr("Refresh")))
                    .on_click(cx.listener(|this, _, _, cx| this.locate_ide_checkout(cx))),
            )
            .child({
                // Closes what shows the tree: IDE mode first, as it covers more.
                let (command, hint) = match self.ide_on() {
                    true => (Command::ToggleIdeMode, crate::i18n::tr("Leave IDE Mode")),
                    false => (Command::ToggleExplorer, crate::i18n::tr("Close Explorer")),
                };
                button("icons/close.svg", "ide-leave")
                    .tooltip(self.hint(hint))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.command(command, window, cx);
                    }))
            })
    }

    /// The panel standing in the sidebar's place while the mode is on.
    pub(crate) fn render_ide_tree(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let body = match &self.ide.listing {
            Listing::Locating => div()
                .p_3()
                .text_color(rgb(theme.muted))
                .child(crate::i18n::tr("Reading the checkout\u{2026}"))
                .into_any_element(),
            Listing::Failed(error) => div()
                .debug_selector(|| "ide-tree-error".into())
                .p_3()
                .text_color(rgb(theme.muted))
                .child(error.clone())
                .into_any_element(),
            Listing::Ready(tree) => {
                let count = tree.rows().len();
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        uniform_list(
                            "ide-tree",
                            count,
                            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                let Listing::Ready(tree) = &this.ide.listing else {
                                    return Vec::new();
                                };
                                tree.rows()
                                    .get(range)
                                    .unwrap_or_default()
                                    .iter()
                                    .map(|row| this.tree_row(row, cx))
                                    .collect()
                            }),
                        )
                        .track_scroll(&self.ide.scroll)
                        .flex_1()
                        .min_h_0(),
                    )
                    .when(tree.changed_only && count == 0, |panel| {
                        panel.child(
                            div()
                                .debug_selector(|| "ide-tree-no-changes".into())
                                .flex_none()
                                .p_3()
                                .text_color(rgb(theme.muted))
                                .child(crate::i18n::tr("No changes against Git")),
                        )
                    })
                    .when(tree.truncated, |panel| {
                        panel.child(div().flex_none().p_2().text_color(rgb(theme.muted)).child(
                            crate::i18n::trf("Showing the first {} files", &[&tree.count]),
                        ))
                    })
                    .into_any_element()
            }
        };
        div()
            .debug_selector(|| "ide-tree".into())
            .flex_none()
            .w(px(width))
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(rgb(theme.active))
            .bg(self.fill().ground())
            .text_font(&self.config.ui)
            .text_size(px(self.config.ui.size))
            .relative()
            .child(self.tree_header(cx))
            .children(self.render_commit_bar(cx))
            .children(self.render_naming(cx))
            .child(body)
            .children(self.render_project_picker(HEADER_HEIGHT, cx))
            .children(self.render_task_list(HEADER_HEIGHT, cx))
            .children(self.render_tree_menu(cx))
            .into_any_element()
    }
}
