//! The tree's file commands: a row's right-click menu and the header's
//! buttons start one, a field under the header takes the new name, and
//! Delete Permanently asks first in the same place. Move to Trash does not
//! ask: the trash gives it back. The change itself runs on the
//! background executor; the tree is read again when it lands.
use super::files::{self, Change};
use crate::{
    HerdrWindow,
    fonts::StyledFont,
    i18n::{tr, trf},
    search_input::SearchInput,
    search_scope::Exclusions,
    window::Flash,
};
use gpui::{prelude::*, *};

/// The menu a right-click opens on a row.
pub(super) struct Menu {
    path: String,
    folder: bool,
    position: Point<Pixels>,
}

/// A menu item that acts at once, with no field to fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Blame,
    CopyPath,
    CopyRelativePath,
    Explain,
    FindInFolder,
    History,
    Reveal,
    ToggleExcluded,
    Trash,
}

/// What the field under the header is asking for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Ask {
    /// A new file, or folder, in folder `dir` ("" for the project's top).
    Create {
        dir: String,
        folder: bool,
    },
    Rename {
        path: String,
    },
    Delete {
        path: String,
        folder: bool,
    },
}

pub(super) struct Naming {
    ask: Ask,
    /// The name being typed; Delete has none.
    input: Option<Entity<SearchInput>>,
}

/// `name` in folder `dir`, both relative to the project.
fn joined(dir: &str, name: &str) -> String {
    match dir {
        "" => name.trim().to_owned(),
        dir => format!("{dir}/{}", name.trim()),
    }
}

/// The folder holding `path`.
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The last part of `path`.
fn base(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

impl HerdrWindow {
    /// Leaves `path`, a folder or file of the project, out of search, or
    /// lets it back in, and says which.
    pub(super) fn toggle_excluded(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(root) = self.ide.root.clone() else {
            return;
        };
        let excluded = Exclusions::toggle(cx, &root, path);
        self.ide.excluded = Exclusions::matcher(cx, &root);
        let text = match excluded {
            true => trf("{} is left out of search", &[&path]),
            false => trf("{} is searched again", &[&path]),
        };
        self.show_flash(Flash::success(text), cx);
        cx.notify();
    }

    /// Closes the code tabs showing `path` or a file under it. A tab with
    /// unsaved changes asks first, as closing it by hand does.
    fn close_code_tabs_under(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tabs: Vec<_> = self
            .code_views
            .iter()
            .filter(|(_, view)| view.editor.read(cx).path().starts_with(path))
            .map(|(&id, _)| id)
            .collect();
        for id in tabs {
            self.close_browser_tab(id, window, cx);
        }
    }

    /// Reads the file at `path` off the UI thread, no more than the helper
    /// takes, and asks the helper about it. A link is refused, so nothing
    /// outside the checkout is read, and the card always asks before
    /// sending: the user has not seen what the file holds.
    fn explain_tree_file(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(full) = self.ide.root.as_ref().map(|root| root.join(path)) else {
            return;
        };
        let name = base(path).to_owned();
        let read = cx.background_executor().spawn(async move {
            use std::io::Read;
            // Opening a FIFO with no writer would hold this thread for good.
            if !std::fs::symlink_metadata(&full)?.is_file() {
                return Err(std::io::Error::other("not a regular file"));
            }
            let mut bytes = Vec::new();
            std::fs::File::open(&full)?
                .take(crate::assist::MAX_INPUT as u64)
                .read_to_end(&mut bytes)?;
            Ok::<_, std::io::Error>(String::from_utf8_lossy(&bytes).into_owned())
        });
        cx.spawn(async move |this, cx| {
            let text = read.await;
            let _ = this.update(cx, |this, cx| match text {
                Ok(text) => {
                    let subject = crate::window::explain::Subject::Code(name);
                    this.ask_assistant(subject, text, true, cx);
                }
                Err(error) => {
                    let text = trf("Could not read {}: {}", &[&name, &error]);
                    this.show_flash(Flash::warning(text), cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn open_tree_menu(
        &mut self,
        path: String,
        folder: bool,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.ide.menu = Some(Menu {
            path,
            folder,
            position,
        });
        cx.notify();
    }

    /// Starts `ask`: a field for the name, filled with the current one when
    /// renaming, or the question before a delete.
    pub(super) fn begin_naming(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        self.ide.menu = None;
        let (placeholder, seed) = match &ask {
            Ask::Create { folder: false, .. } => (tr("New file name"), None),
            Ask::Create { folder: true, .. } => (tr("New folder name"), None),
            Ask::Rename { path } => (tr("New name"), Some(base(path).to_owned())),
            Ask::Delete { .. } => {
                self.ide.naming = Some(Naming { ask, input: None });
                cx.notify();
                return;
            }
        };
        let font = self.config.ui.clone();
        let theme = self.theme.clone();
        let input = cx.new(|cx| {
            let mut input = SearchInput::new(cx);
            input.set_placeholder(placeholder, cx);
            input.set_appearance(font, theme, cx);
            if let Some(seed) = &seed {
                input.set_text_selected(seed, cx);
            }
            input
        });
        window.focus(&input.read(cx).focus.clone(), cx);
        self.ide.naming = Some(Naming {
            ask,
            input: Some(input),
        });
        cx.notify();
    }

    pub(super) fn cancel_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ide.naming = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Does what the field asks, with the name typed.
    pub(super) fn commit_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(naming), Some(root)) = (&self.ide.naming, self.ide.root.clone()) else {
            return;
        };
        let typed = naming
            .input
            .as_ref()
            .map(|input| input.read(cx).text().to_owned())
            .unwrap_or_default();
        let change = match &naming.ask {
            Ask::Create { dir, folder } => Change::Create {
                path: joined(dir, &typed),
                folder: *folder,
            },
            Ask::Rename { path } => Change::Rename {
                from: path.clone(),
                to: joined(parent(path), &typed),
            },
            Ask::Delete { path, .. } => Change::Delete { path: path.clone() },
        };
        self.cancel_naming(window, cx);
        self.apply_tree_change(root, change, window, cx);
    }

    /// Does `change` in the checkout at `root` off the UI thread, then shows
    /// what it made and reads the tree again.
    fn apply_tree_change(
        &mut self,
        root: std::path::PathBuf,
        change: Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opens = matches!(change, Change::Create { folder: false, .. });
        // A tab left open on a removed file would make it again on save.
        let removed = match &change {
            Change::Trash { path } | Change::Delete { path } => Some(root.join(path)),
            _ => None,
        };
        let trashed = match &change {
            Change::Trash { path } => Some(base(path).to_owned()),
            _ => None,
        };
        let task = cx
            .background_executor()
            .spawn(async move { files::apply(&root, &change) });
        cx.spawn_in(window, async move |this, cx| {
            let done = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match done {
                    Ok(Some(path)) => {
                        if let Some(root) = this.ide.root.clone() {
                            this.reveal_in_tree(&root.join(&path));
                        }
                        if opens {
                            this.open_from_tree(&path, window, cx);
                        }
                    }
                    Ok(None) => {
                        if let Some(removed) = removed {
                            this.close_code_tabs_under(&removed, window, cx);
                        }
                        if let Some(name) = trashed {
                            let text = trf("Moved {} to the trash", &[&name]);
                            this.show_flash(Flash::success(text), cx);
                        }
                    }
                    Err(error) => {
                        let error = crate::Error::from(error);
                        this.show_flash(Flash::warning(error.to_string()), cx);
                    }
                }
                this.read_ide_tree(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The field, or the question, under the header.
    pub(super) fn render_naming(&self, cx: &mut Context<Self>) -> Option<Div> {
        let naming = self.ide.naming.as_ref()?;
        let theme = &self.theme;
        let bar = div()
            .debug_selector(|| "ide-naming".into())
            .flex_none()
            .px(px(8.))
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(6.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "enter" => this.commit_naming(window, cx),
                    "escape" => this.cancel_naming(window, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }));
        let button = |id: &'static str, label: &'static str, colour: u32| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex_none()
                .px_2()
                .py(px(2.))
                .rounded(px(crate::config::corners::small()))
                .cursor_pointer()
                .text_color(rgb(colour))
                .hover(|button| button.bg(rgb(theme.active)))
                .child(label)
        };
        Some(match (&naming.ask, &naming.input) {
            (Ask::Delete { path, folder }, _) => bar
                .child(div().flex_1().min_w_0().truncate().child(match folder {
                    true => trf(
                        "Delete the folder {} and everything in it for good?",
                        &[&base(path)],
                    ),
                    false => trf("Delete {} for good?", &[&base(path)]),
                }))
                .child(
                    button(
                        "ide-delete-confirm",
                        tr("Delete"),
                        theme.ink(theme.palette[1]),
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.commit_naming(window, cx))),
                )
                .child(
                    button("ide-delete-cancel", tr("Cancel"), theme.muted).on_click(
                        cx.listener(|this, _, window, cx| this.cancel_naming(window, cx)),
                    ),
                ),
            (_, Some(input)) => bar.child(div().flex_1().min_w_0().child(input.clone())),
            (_, None) => return None,
        })
    }

    /// The right-click menu, drawn over everything at the pointer.
    pub(super) fn render_tree_menu(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let menu = self.ide.menu.as_ref()?;
        let theme = &self.theme;
        let dir = match menu.folder {
            true => menu.path.clone(),
            false => parent(&menu.path).to_owned(),
        };
        let item = |id: &'static str, label: &'static str, ask: Ask, danger: bool| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .px(px(10.))
                .py(px(4.))
                .rounded(px(crate::config::corners::small()))
                .cursor_pointer()
                .when(danger, |item| {
                    item.text_color(rgb(theme.ink(theme.palette[1])))
                })
                .hover(|item| item.bg(rgb(theme.active)))
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.begin_naming(ask.clone(), window, cx);
                }))
        };
        let (path, folder) = (menu.path.clone(), menu.folder);
        let excluded = self
            .ide
            .root
            .as_deref()
            .is_some_and(|root| Exclusions::patterns(cx, root).contains(&path));
        let action = |id: &'static str, label: &'static str, run: Action| {
            let path = path.clone();
            let dir = dir.clone();
            div()
                .id(id)
                .debug_selector(move || id.into())
                .px(px(10.))
                .py(px(4.))
                .rounded(px(crate::config::corners::small()))
                .cursor_pointer()
                .hover(|item| item.bg(rgb(theme.active)))
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.ide.menu = None;
                    match run {
                        Action::FindInFolder => this.open_code_search_in(
                            crate::code_search::Mode::Text,
                            Some(dir.clone()),
                            window,
                            cx,
                        ),
                        Action::Blame => this.blame_from_tree(&path, window, cx),
                        Action::CopyPath => {
                            if let Some(full) = this.ide.root.as_ref().map(|root| root.join(&path))
                            {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    full.to_string_lossy().into_owned(),
                                ));
                            }
                        }
                        Action::CopyRelativePath => {
                            cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
                        }
                        Action::Reveal => {
                            if let Some(full) = this.ide.root.as_ref().map(|root| root.join(&path))
                            {
                                cx.reveal_path(&full);
                            }
                        }
                        Action::History => this.open_review_history(&path, window, cx),
                        Action::Explain => this.explain_tree_file(&path, cx),
                        Action::ToggleExcluded => this.toggle_excluded(&path, cx),
                        Action::Trash => {
                            if let Some(root) = this.ide.root.clone() {
                                let change = Change::Trash { path: path.clone() };
                                this.apply_tree_change(root, change, window, cx);
                            }
                        }
                    }
                }))
        };
        let rule = || div().my(px(4.)).h(px(1.)).bg(rgb(theme.active));
        Some(deferred(
            anchored().position(menu.position).child(
                div()
                    .debug_selector(|| "ide-tree-menu".into())
                    .min_w(px(160.))
                    .p(px(4.))
                    .flex()
                    .flex_col()
                    .rounded(px(crate::config::corners::control()))
                    .border_1()
                    .border_color(rgb(theme.active))
                    .bg(rgb(theme.surface))
                    .text_color(rgb(theme.foreground))
                    .text_font(&self.config.ui)
                    .text_size(px(self.config.ui.size))
                    .shadow_lg()
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.ide.menu = None;
                        cx.notify();
                    }))
                    .child(action(
                        "ide-menu-find",
                        match folder {
                            true => tr("Find in Folder\u{2026}"),
                            false => tr("Find in This Folder\u{2026}"),
                        },
                        Action::FindInFolder,
                    ))
                    .child(action(
                        "ide-menu-exclude",
                        match excluded {
                            true => tr("Include in Search"),
                            false => tr("Exclude from Search"),
                        },
                        Action::ToggleExcluded,
                    ))
                    .child(action(
                        "ide-menu-history",
                        tr("Show Git History"),
                        Action::History,
                    ))
                    .when(!folder, |menu| {
                        menu.child(action("ide-menu-blame", tr("Blame"), Action::Blame))
                            .child(action(
                                "ide-menu-explain",
                                tr("Explain with AI"),
                                Action::Explain,
                            ))
                    })
                    .child(rule())
                    .child(action(
                        "ide-menu-copy-path",
                        tr("Copy Path"),
                        Action::CopyPath,
                    ))
                    .child(action(
                        "ide-menu-copy-relative-path",
                        tr("Copy Relative Path"),
                        Action::CopyRelativePath,
                    ))
                    .child(action(
                        "ide-menu-reveal",
                        tr("Reveal in File Manager"),
                        Action::Reveal,
                    ))
                    .child(rule())
                    .child(item(
                        "ide-menu-new-file",
                        tr("New File"),
                        Ask::Create {
                            dir: dir.clone(),
                            folder: false,
                        },
                        false,
                    ))
                    .child(item(
                        "ide-menu-new-folder",
                        tr("New Folder"),
                        Ask::Create {
                            dir: dir.clone(),
                            folder: true,
                        },
                        false,
                    ))
                    .child(item(
                        "ide-menu-rename",
                        tr("Rename"),
                        Ask::Rename { path: path.clone() },
                        false,
                    ))
                    .child(action("ide-menu-trash", tr("Move to Trash"), Action::Trash))
                    .child(item(
                        "ide-menu-delete",
                        tr("Delete Permanently"),
                        Ask::Delete { path, folder },
                        true,
                    )),
            ),
        ))
    }
}

#[cfg(test)]
mod tests;
