//! A connection's SQL files on the Databases page: the list, and making,
//! renaming, copying and deleting them on a worker.
use super::{DatabasesEvent, DatabasesPage, results::Ask, ui};
use crate::{
    databases::{self, Connection, files, history},
    i18n::tr,
};
use gpui::{prelude::*, *};
use std::path::PathBuf;

/// A change to a connection's files, made before they are listed again.
pub(super) enum Change {
    Create,
    Duplicate(PathBuf),
    Remove(PathBuf),
    Rename(PathBuf, String),
}

impl DatabasesPage {
    /// Shows or hides `id`'s SQL files, read on a worker.
    pub(super) fn toggle_files(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.expanded.as_ref().is_some_and(|(open, _)| open == id) {
            self.close_files();
            cx.notify();
            return;
        }
        self.read_files(id.to_owned(), None, cx);
    }

    /// Hides the open connection's files and forgets what was begun there:
    /// a delete waiting for its second click, a rename, the last answer.
    /// A listing still on its way is dropped when it lands.
    pub(super) fn close_files(&mut self) {
        self.listed = self.listed.wrapping_add(1);
        self.expanded = None;
        self.query = None;
        self.renaming = None;
        self.confirm_file = None;
        self.shown = None;
        self.history.clear();
    }

    /// Lists `id`'s files after `change`; a new file opens in a code tab.
    pub(super) fn read_files(
        &mut self,
        id: String,
        change: Option<Change>,
        cx: &mut Context<Self>,
    ) {
        self.listed = self.listed.wrapping_add(1);
        let listed = self.listed;
        let task = cx.background_executor().spawn({
            let id = id.clone();
            async move {
                let root = files::root()?;
                let made = match change {
                    Some(Change::Create) => Some(files::create(&root, &id)?),
                    Some(Change::Duplicate(path)) => {
                        files::duplicate(&path)?;
                        None
                    }
                    Some(Change::Remove(path)) => {
                        files::remove(&path)?;
                        None
                    }
                    Some(Change::Rename(path, name)) => {
                        files::rename(&path, &name)?;
                        None
                    }
                    None => None,
                };
                let history = history::load(&root, &id)?;
                Ok::<_, databases::Error>((files::list(&root, &id)?, made, history))
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                // A file the user asked for opens even if the panel moved on.
                if let Ok((_, Some(path), _)) = &result {
                    cx.emit(DatabasesEvent::Edit(path.clone()));
                }
                // Only the latest request shows its list or its error.
                if this.listed != listed {
                    return;
                }
                match result {
                    Ok((list, _, history)) => {
                        this.history = history;
                        if this.expanded.as_ref().is_none_or(|(open, _)| *open != id) {
                            this.close_files();
                            this.query =
                                Some(this.input("", tr("SELECT … or a Redis command"), cx));
                        }
                        this.error = None;
                        this.expanded = Some((id, list));
                    }
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Starts renaming `path`, its name selected in a field.
    fn begin_rename(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let input = self.input(&stem, "", cx);
        let focus = input.read(cx).focus.clone();
        window.focus(&focus, cx);
        self.renaming = Some((path, input));
        cx.notify();
    }

    /// Renames the file being renamed to what its field holds.
    pub(super) fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let (Some((path, input)), Some((id, _))) = (self.renaming.take(), &self.expanded) else {
            return;
        };
        let name = input.read(cx).text().to_owned();
        self.read_files(id.clone(), Some(Change::Rename(path, name)), cx);
        cx.notify();
    }

    pub(super) fn files_view(
        &self,
        index: usize,
        connection: &Connection,
        list: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let id = connection.id.clone();
        let mut view = div()
            .debug_selector(move || format!("databases-files-list-{index}"))
            .flex()
            .flex_col()
            .ml(px(16.))
            .pl(px(10.))
            .border_l_2()
            .border_color(rgb(theme.active))
            .child(self.query_bar(index, connection, cx))
            .children(self.ai_view(index, cx))
            .children(self.history_view(index, cx))
            .children(self.answer_view(index, connection, cx));
        let idle = !self.asking();
        for (number, path) in list.iter().enumerate() {
            let key = format!("{index}-{number}");
            if let Some((_, input)) = self.renaming.as_ref().filter(|(each, _)| each == path) {
                view = view.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .py(px(4.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .border_1()
                                .rounded(px(crate::config::corners::control()))
                                .border_color(rgb(theme.active))
                                .child(input.clone()),
                        )
                        .child(
                            ui::button(
                                theme,
                                format!("databases-file-cancel-{key}"),
                                tr("Cancel"),
                                true,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.renaming = None;
                                cx.notify();
                            })),
                        )
                        .child(
                            ui::button(
                                theme,
                                format!("databases-file-save-{key}"),
                                tr("Save"),
                                true,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.commit_rename(cx))),
                        ),
                );
                continue;
            }
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let confirming = self.confirm_file.as_ref() == Some(path);
            let (edit, here, run, rename, copy, remove) = (
                path.clone(),
                path.clone(),
                path.clone(),
                path.clone(),
                path.clone(),
                path.clone(),
            );
            let (connection, shown) = (connection.clone(), connection.clone());
            let id = id.clone();
            view = view.child(
                ui::row(theme, format!("databases-file-{key}"), name)
                    .control(
                        ui::button(theme, format!("databases-file-run-{key}"), tr("Run"), idle)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.asking() {
                                    this.ask(&shown, Ask::File(here.clone()), cx);
                                }
                            })),
                    )
                    .control(
                        ui::button(
                            theme,
                            format!("databases-file-edit-{key}"),
                            tr("Edit"),
                            true,
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(DatabasesEvent::Edit(edit.clone()));
                        })),
                    )
                    .control(
                        ui::button(
                            theme,
                            format!("databases-file-tab-{key}"),
                            tr("In terminal"),
                            true,
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(DatabasesEvent::Open {
                                connection: Box::new(connection.clone()),
                                file: Some(run.clone()),
                            });
                        })),
                    )
                    .control(
                        ui::button(
                            theme,
                            format!("databases-file-rename-{key}"),
                            tr("Rename"),
                            true,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.begin_rename(rename.clone(), window, cx)
                            },
                        )),
                    )
                    .control(
                        ui::button(
                            theme,
                            format!("databases-file-copy-{key}"),
                            tr("Duplicate"),
                            true,
                        )
                        .on_click(cx.listener({
                            let id = id.clone();
                            move |this, _, _, cx| {
                                this.read_files(
                                    id.clone(),
                                    Some(Change::Duplicate(copy.clone())),
                                    cx,
                                )
                            }
                        })),
                    )
                    .control(
                        ui::danger_button(
                            theme,
                            format!("databases-file-delete-{key}"),
                            if confirming {
                                tr("Confirm delete")
                            } else {
                                tr("Delete")
                            },
                            true,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.confirm_file.as_ref() != Some(&remove) {
                                this.confirm_file = Some(remove.clone());
                                return cx.notify();
                            }
                            this.confirm_file = None;
                            this.read_files(id.clone(), Some(Change::Remove(remove.clone())), cx);
                        })),
                    ),
            );
        }
        view.child(
            div().flex().py(px(6.)).child(
                ui::button(
                    theme,
                    format!("databases-file-new-{index}"),
                    tr("New SQL file"),
                    true,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.read_files(id.clone(), Some(Change::Create), cx)
                })),
            ),
        )
    }
}
