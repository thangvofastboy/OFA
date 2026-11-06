//! The Databases page, shown in the orchestrator's Databases tab: the saved
//! connections (see [`crate::databases`]), a form to add or change one, and
//! each connection's SQL files. Opening a connection, running a file, or
//! editing one is asked of the window through [`DatabasesEvent`]; reading and
//! writing the list, the keyring and the files runs on the background
//! executor, and the page shows what the last job left.
use super::super::ui;
use crate::{
    config::{FontConfig, Theme},
    databases::{self, Connection, Kind, files, secret, store},
    i18n::{tr, trf, trk},
    search_input::SearchInput,
};
use gpui::{prelude::*, *};
use std::{collections::BTreeSet, path::PathBuf};

/// What the page asks the window to do.
#[derive(Clone, Debug)]
pub(crate) enum DatabasesEvent {
    /// Open the connection's client in a new tab, with `file` fed in.
    Open {
        connection: Box<Connection>,
        file: Option<PathBuf>,
    },
    /// Open a SQL file in a code tab.
    Edit(PathBuf),
}

impl EventEmitter<DatabasesEvent> for DatabasesPage {}

/// A form field, in the order the form shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Name,
    Host,
    Port,
    User,
    Database,
    Path,
    Password,
}

impl Field {
    /// The fields `kind` uses.
    fn of(kind: Kind) -> &'static [Self] {
        if kind.is_file() {
            &[Self::Name, Self::Path]
        } else {
            &[
                Self::Name,
                Self::Host,
                Self::Port,
                Self::User,
                Self::Database,
                Self::Password,
            ]
        }
    }

    fn label(self, kind: Kind) -> &'static str {
        match self {
            Self::Name => trk("Name"),
            Self::Host => trk("Host"),
            Self::Port => trk("Port"),
            Self::User => trk("User"),
            Self::Database if kind == Kind::Redis => trk("Database number"),
            Self::Database => trk("Database"),
            Self::Path => trk("Database file"),
            Self::Password => trk("Password"),
        }
    }
}

/// The add or change form: the connection being changed, if any, and one
/// text field per [`Field`].
struct Form {
    id: Option<String>,
    kind: Kind,
    inputs: Vec<(Field, Entity<SearchInput>)>,
}

pub(crate) struct DatabasesPage {
    connections: Vec<Connection>,
    /// A delete waiting for its second click.
    confirm_delete: Option<String>,
    error: Option<String>,
    /// The connection whose files are shown, and those files.
    expanded: Option<(String, Vec<PathBuf>)>,
    font: FontConfig,
    form: Option<Form>,
    in_flight: usize,
    /// The connections with a password in the keyring.
    passwords: BTreeSet<String>,
    theme: Theme,
}

impl DatabasesPage {
    pub(crate) fn new(theme: Theme, font: FontConfig, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            connections: Vec::new(),
            confirm_delete: None,
            error: None,
            expanded: None,
            font,
            form: None,
            in_flight: 0,
            passwords: BTreeSet::new(),
            theme,
        };
        page.reload(cx);
        page
    }

    /// A page that reads nothing, for tests: the real one reads the user's
    /// list and keyring.
    #[cfg(test)]
    pub(crate) fn detached(theme: Theme, font: FontConfig, connections: Vec<Connection>) -> Self {
        Self {
            connections,
            confirm_delete: None,
            error: None,
            expanded: None,
            font,
            form: None,
            in_flight: 0,
            passwords: BTreeSet::new(),
            theme,
        }
    }

    pub(crate) fn set_look(&mut self, theme: &Theme, font: &FontConfig) {
        if &self.theme != theme {
            self.theme = theme.clone();
        }
        if &self.font != font {
            self.font = font.clone();
        }
    }

    /// Reads the list and which connections have a password again.
    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        self.run(cx, |_| Ok(()));
    }

    /// Runs `job` on the file's whole list off the UI thread, then shows the
    /// list as it is after, and why the job failed if it did. Jobs hold one
    /// lock for the process, so two saves from any windows never interleave
    /// their read and write. A keyring that cannot be read only hides which
    /// connections have a password.
    fn run(
        &mut self,
        cx: &mut Context<Self>,
        job: impl FnOnce(&[Connection]) -> databases::Result<()> + Send + 'static,
    ) {
        self.in_flight += 1;
        let task = cx.background_executor().spawn(async move {
            let _turn = databases::edit_lock();
            let done = store::path().and_then(|path| job(&store::load_raw(&path)?));
            let shown = store::path()
                .and_then(|path| store::load(&path))
                .map(|connections| {
                    let passwords: BTreeSet<String> =
                        secret::load().unwrap_or_default().into_keys().collect();
                    (connections, passwords)
                });
            (done, shown)
        });
        cx.spawn(async move |this, cx| {
            let (done, shown) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.in_flight = this.in_flight.saturating_sub(1);
                this.error = None;
                match shown {
                    Ok((connections, passwords)) => {
                        this.connections = connections;
                        this.passwords = passwords;
                    }
                    Err(error) => this.error = Some(error.to_string()),
                }
                if let Err(error) = done {
                    this.error = Some(error.to_string());
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the form for a new connection of `kind`, or for changing
    /// `editing`. Switching a new form's kind keeps what was typed in the
    /// fields both kinds have.
    fn begin(
        &mut self,
        kind: Kind,
        editing: Option<&Connection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (font, theme) = (self.font.clone(), self.theme.clone());
        let typed: Vec<(Field, String)> = self
            .form
            .as_ref()
            .filter(|_| editing.is_none())
            .map(|form| {
                form.inputs
                    .iter()
                    .map(|(field, input)| (*field, input.read(cx).text().to_owned()))
                    .collect()
            })
            .unwrap_or_default();
        let inputs: Vec<(Field, Entity<SearchInput>)> = Field::of(kind)
            .iter()
            .map(|&field| {
                // The port is the kind's own, so a switch does not carry it.
                let text = match editing {
                    Some(connection) => value(connection, field),
                    None => typed
                        .iter()
                        .find(|(each, _)| *each == field && field != Field::Port)
                        .map(|(_, text)| text.clone())
                        .unwrap_or_default(),
                };
                let input = cx.new(SearchInput::new);
                input.update(cx, |input, cx| {
                    input.set_appearance(font.clone(), theme.clone(), cx);
                    input.set_text_selected(&text, cx);
                    input.set_placeholder(placeholder(kind, field, editing.is_some()), cx);
                    input.set_masked(field == Field::Password, cx);
                });
                (field, input)
            })
            .collect();
        if let Some((_, first)) = inputs.first() {
            let focus = first.read(cx).focus.clone();
            window.focus(&focus, cx);
        }
        self.form = Some(Form {
            id: editing.map(|connection| connection.id.clone()),
            kind,
            inputs,
        });
        self.error = None;
        cx.notify();
    }

    /// Saves the form: the connection to the list, and a typed password to
    /// the keyring. An empty password keeps the one already saved.
    fn commit(&mut self, cx: &mut Context<Self>) {
        let Some(form) = &self.form else {
            return;
        };
        if form
            .inputs
            .iter()
            .any(|(_, input)| input.read(cx).is_composing())
        {
            return;
        }
        let raw = |field| {
            form.inputs
                .iter()
                .find(|(each, _)| *each == field)
                .map(|(_, input)| input.read(cx).text().to_owned())
                .unwrap_or_default()
        };
        let text = |field| raw(field).trim().to_owned();
        let name = text(Field::Name);
        let port = text(Field::Port);
        let port = if port.is_empty() {
            None
        } else if let Ok(port) = port.parse::<u16>() {
            Some(port)
        } else {
            self.error = Some(trf("{} is not a port", &[&port]));
            cx.notify();
            return;
        };
        let path = text(Field::Path);
        let connection = Connection {
            id: form
                .id
                .clone()
                .unwrap_or_else(|| store::new_id(&self.connections, &name)),
            name,
            kind: form.kind,
            host: text(Field::Host),
            port,
            user: text(Field::User),
            database: text(Field::Database),
            path: (!path.is_empty()).then(|| PathBuf::from(path)),
        };
        // A password keeps its spaces: they may be part of it.
        let password = Some(raw(Field::Password)).filter(|password| !password.is_empty());
        let taken = self.connections.iter().any(|other| {
            other.id != connection.id
                && other
                    .name
                    .trim()
                    .eq_ignore_ascii_case(connection.name.trim())
        });
        // Checked before the form closes, so what was typed is kept to fix.
        let checked = if taken {
            Err(databases::Error::Duplicate(
                connection.name.trim().to_owned(),
            ))
        } else {
            connection.validate()
        };
        if let Err(error) = checked {
            self.error = Some(error.to_string());
            cx.notify();
            return;
        }
        if self.in_flight > 0 {
            return;
        }
        self.form = None;
        self.run(cx, move |list| {
            let next = store::upsert(list, connection.clone())?;
            store::save(&store::path()?, &next)?;
            match password {
                Some(password) => secret::set(&connection.id, Some(&password)),
                None => Ok(()),
            }
        });
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.form.is_none() {
            return;
        }
        match event.keystroke.key.as_str() {
            "enter" => {
                self.commit(cx);
                cx.stop_propagation();
            }
            "escape" => {
                self.form = None;
                cx.notify();
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    /// Shows or hides `id`'s SQL files, read on a worker.
    fn toggle_files(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.expanded.as_ref().is_some_and(|(open, _)| open == id) {
            self.expanded = None;
            cx.notify();
            return;
        }
        self.read_files(id.to_owned(), None, cx);
    }

    /// Lists `id`'s files, after making a new one when `create`; a new file
    /// opens in a code tab.
    fn read_files(&mut self, id: String, create: Option<()>, cx: &mut Context<Self>) {
        let task = cx.background_executor().spawn({
            let id = id.clone();
            async move {
                let root = files::root()?;
                let made = match create {
                    Some(()) => Some(files::create(&root, &id)?),
                    None => None,
                };
                Ok::<_, databases::Error>((files::list(&root, &id)?, made))
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok((list, made)) => {
                        this.expanded = Some((id, list));
                        if let Some(path) = made {
                            cx.emit(DatabasesEvent::Edit(path));
                        }
                    }
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn form_view(&self, form: &Form, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let view = cx.entity().downgrade();
        let editing = form.id.clone();
        let kinds: Vec<(Kind, &'static str)> =
            Kind::ALL.iter().map(|&kind| (kind, kind.label())).collect();
        let mut panel = div()
            .debug_selector(|| "databases-form".into())
            .flex()
            .flex_col()
            .gap(px(6.))
            .p(px(10.))
            .rounded(px(crate::config::corners::panel()))
            .bg(rgb(theme.surface))
            .child(
                ui::row(theme, "databases-form-kind", tr("Kind")).control(ui::segmented(
                    theme,
                    "databases-form-kinds",
                    &kinds,
                    Some(form.kind),
                    // A saved connection keeps its kind: its fields differ.
                    editing.is_none(),
                    move |kind, window, cx| {
                        let _ = view.update(cx, |this, cx| this.begin(kind, None, window, cx));
                    },
                )),
            );
        for (field, input) in &form.inputs {
            panel = panel.child(
                ui::row(
                    theme,
                    format!("databases-form-{field:?}"),
                    tr(field.label(form.kind)),
                )
                .control(
                    div()
                        .w(px(240.))
                        .border_1()
                        .rounded(px(crate::config::corners::control()))
                        .border_color(rgb(theme.active))
                        .child(input.clone()),
                ),
            );
        }
        panel.child(
            div()
                .flex()
                .justify_end()
                .gap(px(6.))
                .child(
                    ui::button(theme, "databases-form-cancel", tr("Cancel"), true).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.form = None;
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    ui::button(
                        theme,
                        "databases-form-save",
                        tr("Save"),
                        self.in_flight == 0,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.commit(cx))),
                ),
        )
    }

    fn connection_row(&self, index: usize, connection: &Connection, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let id = connection.id.clone();
        let mut detail = format!(
            "{} \u{b7} {}",
            connection.kind.label(),
            connection.summary()
        );
        if self.passwords.contains(&id) {
            detail.push_str(&format!(" \u{b7} {}", tr("password saved")));
        }
        let open = connection.clone();
        let edit = connection.clone();
        let confirming = self.confirm_delete.as_deref() == Some(id.as_str());
        let expanded = self.expanded.as_ref().filter(|(open, _)| *open == id);
        let row = ui::row(
            theme,
            format!("databases-row-{index}"),
            connection.name.clone(),
        )
        .description(detail)
        .control(
            ui::button(theme, format!("databases-open-{index}"), tr("Open"), true).on_click(
                cx.listener(move |_, _, _, cx| {
                    cx.emit(DatabasesEvent::Open {
                        connection: Box::new(open.clone()),
                        file: None,
                    });
                }),
            ),
        )
        .control(
            ui::button(
                theme,
                format!("databases-files-{index}"),
                if expanded.is_some() {
                    tr("Hide SQL")
                } else {
                    tr("SQL files")
                },
                true,
            )
            .on_click(cx.listener({
                let id = id.clone();
                move |this, _, _, cx| this.toggle_files(&id, cx)
            })),
        )
        .control(
            ui::button(theme, format!("databases-edit-{index}"), tr("Edit"), true).on_click(
                cx.listener(move |this, _, window, cx| {
                    this.begin(edit.kind, Some(&edit), window, cx)
                }),
            ),
        )
        .control(
            ui::danger_button(
                theme,
                format!("databases-delete-{index}"),
                if confirming {
                    tr("Confirm delete")
                } else {
                    tr("Delete")
                },
                self.in_flight == 0,
            )
            .on_click(cx.listener({
                let id = id.clone();
                move |this, _, _, cx| {
                    if this.in_flight > 0 {
                        return;
                    }
                    if this.confirm_delete.as_deref() != Some(id.as_str()) {
                        this.confirm_delete = Some(id.clone());
                        return cx.notify();
                    }
                    this.confirm_delete = None;
                    let id = id.clone();
                    this.run(cx, move |list| {
                        let next: Vec<Connection> =
                            list.iter().filter(|each| each.id != id).cloned().collect();
                        store::save(&store::path()?, &next)?;
                        // The files stay: they are the user's work.
                        secret::set(&id, None)
                    });
                }
            })),
        );
        let mut block = div().flex().flex_col().child(row);
        if let Some((_, list)) = expanded {
            block = block.child(self.files_view(index, connection, list, cx));
        }
        block
    }

    fn files_view(
        &self,
        index: usize,
        connection: &Connection,
        list: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let mut view = div()
            .debug_selector(move || format!("databases-files-list-{index}"))
            .flex()
            .flex_col()
            .ml(px(16.))
            .pl(px(10.))
            .border_l_2()
            .border_color(rgb(theme.active));
        for (number, path) in list.iter().enumerate() {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let (edit, run, connection) = (path.clone(), path.clone(), connection.clone());
            view = view.child(
                ui::row(theme, format!("databases-file-{index}-{number}"), name)
                    .control(
                        ui::button(
                            theme,
                            format!("databases-file-edit-{index}-{number}"),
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
                            format!("databases-file-run-{index}-{number}"),
                            tr("Run"),
                            true,
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(DatabasesEvent::Open {
                                connection: Box::new(connection.clone()),
                                file: Some(run.clone()),
                            });
                        })),
                    ),
            );
        }
        let id = connection.id.clone();
        view.child(
            div().flex().py(px(6.)).child(
                ui::button(
                    theme,
                    format!("databases-file-new-{index}"),
                    tr("New SQL file"),
                    true,
                )
                .on_click(
                    cx.listener(move |this, _, _, cx| this.read_files(id.clone(), Some(()), cx)),
                ),
            ),
        )
    }
}

/// The value `field` shows when changing `connection`; never its password.
fn value(connection: &Connection, field: Field) -> String {
    match field {
        Field::Name => connection.name.clone(),
        Field::Host => connection.host.clone(),
        Field::Port => connection
            .port
            .map(|port| port.to_string())
            .unwrap_or_default(),
        Field::User => connection.user.clone(),
        Field::Database => connection.database.clone(),
        Field::Path => connection
            .path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
        Field::Password => String::new(),
    }
}

fn placeholder(kind: Kind, field: Field, editing: bool) -> &'static str {
    match field {
        Field::Name => tr("App (dev)"),
        Field::Host => "localhost",
        Field::Port => match kind {
            Kind::Mysql => "3306",
            Kind::Redis => "6379",
            _ => "5432",
        },
        Field::User => tr("Optional"),
        Field::Database if kind == Kind::Redis => "0",
        Field::Database => tr("Optional"),
        Field::Path => "/home/me/app.db",
        Field::Password if editing => tr("Leave empty to keep the saved one"),
        Field::Password => tr("Optional; saved in the system keyring"),
    }
}

impl Render for DatabasesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let mut list = div().flex().flex_col();
        for (index, connection) in self.connections.clone().iter().enumerate() {
            list = list.child(self.connection_row(index, connection, cx));
        }
        let form = self.form.as_ref().map(|form| self.form_view(form, cx));
        div()
            .debug_selector(|| "databases-page".into())
            .flex()
            .flex_col()
            .min_w_0()
            .on_key_down(cx.listener(Self::key))
            .children(self.error.clone().map(|error| {
                div()
                    .debug_selector(|| "databases-error".into())
                    .mt(px(12.))
                    .text_size(rems(11. / 16.))
                    .text_color(rgb(theme.danger()))
                    .child(error)
            }))
            .child(ui::section(&theme, trk("Databases"), None))
            .child(
                ui::row(&theme, "databases-new", tr("New connection"))
                    .description(tr(
                        "Opens the database's own client (psql, mysql, sqlite3, redis-cli) in a terminal tab. Passwords stay in the system keyring.",
                    ))
                    .control(
                        ui::button(&theme, "databases-new-button", tr("Add"), self.form.is_none())
                            .when(self.form.is_none(), |button| {
                                button.on_click(cx.listener(|this, _, window, cx| {
                                    this.begin(Kind::default(), None, window, cx)
                                }))
                            }),
                    )
                    .control(
                        ui::button(&theme, "databases-refresh", tr("Refresh"), self.in_flight == 0)
                            .when(self.in_flight == 0, |button| {
                                button.on_click(cx.listener(|this, _, _, cx| this.reload(cx)))
                            }),
                    ),
            )
            .children(form)
            .child(list)
            .when(self.connections.is_empty() && self.form.is_none(), |page| {
                page.child(
                    div()
                        .debug_selector(|| "databases-empty".into())
                        .py(px(8.))
                        .text_size(rems(11. / 16.))
                        .text_color(rgb(theme.subtext()))
                        .child(tr("No connections yet. Add one above.")),
                )
            })
    }
}

#[cfg(test)]
mod tests;
