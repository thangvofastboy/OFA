//! Asking a connection something from the Databases page: whether it
//! answers, its tables, a typed query or a SQL file. The client runs on a
//! worker through [`crate::databases::query`], one request at a time, and the
//! page shows the table it gives back.
use super::{DatabasesPage, ui};
use crate::{
    databases::{
        Connection, Kind, files, history,
        query::{self, Answer, Request},
        secret,
    },
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};
use std::path::PathBuf;

/// The most rows drawn; the answer keeps more, and the status says so.
const DRAWN_ROWS: usize = 200;
/// The most columns drawn, so a wide answer is not a wall of cells to lay
/// out on every frame; the status says when some are left out.
const DRAWN_COLUMNS: usize = 40;
const CELL_WIDTH: f32 = 160.;
/// The characters of a query's first line its history row shows.
const HISTORY_LINE: usize = 200;

/// What the page asks a connection.
pub(super) enum Ask {
    Ping,
    Schema,
    Sql(String),
    File(PathBuf),
}

/// The last request: whose, what it was, and its answer once it came.
pub(super) struct Shown {
    id: String,
    title: String,
    ping: bool,
    /// For a schema, each row's schema and table, to preview on a click.
    targets: Vec<(String, String)>,
    outcome: Option<Result<Answer, String>>,
}

impl DatabasesPage {
    /// Whether a request is still running.
    pub(super) fn asking(&self) -> bool {
        self.shown
            .as_ref()
            .is_some_and(|shown| shown.outcome.is_none())
    }

    /// Runs `ask` against `connection` on a worker, with its saved password.
    pub(super) fn ask(&mut self, connection: &Connection, ask: Ask, cx: &mut Context<Self>) {
        self.asked = self.asked.wrapping_add(1);
        let asked = self.asked;
        let title = match &ask {
            Ask::Ping => tr("Test connection").to_owned(),
            Ask::Schema => tr("Tables").to_owned(),
            Ask::Sql(sql) => sql
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(120)
                .collect(),
            Ask::File(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
        };
        let ping = matches!(ask, Ask::Ping);
        let schema = matches!(ask, Ask::Schema);
        self.shown = Some(Shown {
            id: connection.id.clone(),
            title,
            ping,
            targets: Vec::new(),
            outcome: None,
        });
        let typed = match &ask {
            Ask::Sql(sql) => Some(sql.clone()),
            _ => None,
        };
        let connection = connection.clone();
        let task = cx.background_executor().spawn(async move {
            let request = match ask {
                Ask::Ping => Request::Ping,
                Ask::Schema => Request::Schema,
                Ask::Sql(sql) => Request::Sql(sql),
                Ask::File(path) => Request::Sql(files::read(&path)?),
            };
            // A keyring that cannot be read leaves the client without one;
            // a database that needs it says so.
            let password = secret::get(&connection.id).ok().flatten();
            let answer = query::run(&connection, password.as_deref(), &request)?;
            // A query the user typed is kept; a file run is already in its folder.
            let history = match typed {
                // The query ran: a history that cannot be written is logged,
                // not shown as a failure that would get it run twice.
                Some(sql) => files::root()
                    .and_then(|root| history::push(&root, &connection.id, &sql))
                    .inspect_err(|error| tracing::warn!(%error, "Could not keep the query"))
                    .ok(),
                None => None,
            };
            let (answer, targets) = if schema {
                query::tables(answer)
            } else {
                (answer, Vec::new())
            };
            Ok::<_, crate::databases::Error>((answer, targets, history))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.asked != asked {
                    return;
                }
                if let Some(shown) = &mut this.shown {
                    match result {
                        Ok((answer, targets, history)) => {
                            shown.targets = targets;
                            shown.outcome = Some(Ok(answer));
                            // Only the open connection's history is shown.
                            if let Some(list) = history.filter(|_| {
                                this.expanded
                                    .as_ref()
                                    .is_some_and(|(open, _)| *open == shown.id)
                            }) {
                                this.history = list;
                            }
                        }
                        Err(error) => shown.outcome = Some(Err(error.to_string())),
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The connection whose files and query field are open.
    pub(super) fn open_connection(&self) -> Option<Connection> {
        self.expanded
            .as_ref()
            .and_then(|(id, _)| self.connections.iter().find(|each| each.id == *id))
            .cloned()
    }

    /// The error connection `id`'s last request ended with, if it did.
    pub(super) fn last_error(&self, id: &str) -> Option<&str> {
        let shown = self.shown.as_ref().filter(|shown| shown.id == id)?;
        match &shown.outcome {
            Some(Err(error)) => Some(error),
            _ => None,
        }
    }

    /// Runs what the query field holds against the open connection.
    pub(super) fn run_typed(&mut self, cx: &mut Context<Self>) {
        let Some(input) = &self.query else {
            return;
        };
        let sql = input.read(cx).text().trim().to_owned();
        let connection = self.open_connection();
        if let (false, false, Some(connection)) = (sql.is_empty(), self.asking(), connection) {
            self.ask(&connection, Ask::Sql(sql), cx);
        }
    }

    /// The query field and the buttons that ask the connection something.
    pub(super) fn query_bar(
        &self,
        index: usize,
        connection: &Connection,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let idle = !self.asking();
        let (ping, schema) = (connection.clone(), connection.clone());
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .py(px(6.))
            .children(self.query.clone().map(|input| {
                div()
                    .debug_selector(move || format!("databases-query-{index}"))
                    .flex_1()
                    .min_w(px(160.))
                    .border_1()
                    .rounded(px(crate::config::corners::control()))
                    .border_color(rgb(theme.active))
                    .child(input)
            }))
            .child(
                ui::button(
                    theme,
                    format!("databases-query-run-{index}"),
                    tr("Run"),
                    idle,
                )
                .on_click(cx.listener(|this, _, _, cx| this.run_typed(cx))),
            )
            .child(
                ui::button(
                    theme,
                    format!("databases-query-explain-{index}"),
                    tr("Explain the query with AI"),
                    !matches!(self.ai.card, Some(super::assist::Card::Busy(_))),
                )
                .on_click(cx.listener(|this, _, _, cx| this.explain_query(cx))),
            )
            .child(
                ui::button(
                    theme,
                    format!("databases-ping-{index}"),
                    tr("Test connection"),
                    idle,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.asking() {
                        this.ask(&ping, Ask::Ping, cx);
                    }
                })),
            )
            .when(connection.kind != Kind::Redis, |bar| {
                bar.child(
                    ui::button(
                        theme,
                        format!("databases-schema-{index}"),
                        tr("Tables"),
                        idle,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.asking() {
                            this.ask(&schema, Ask::Schema, cx);
                        }
                    })),
                )
            })
    }

    /// The open connection's queries, newest first; a click puts one back in
    /// the query field to run or change.
    pub(super) fn history_view(
        &self,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        if self.history.is_empty() {
            return None;
        }
        let theme = &self.theme;
        let mut list = div()
            .id(("databases-history-list", index))
            .debug_selector(move || format!("databases-history-{index}"))
            .flex()
            .flex_col()
            .max_h(px(160.))
            .overflow_scroll()
            .text_size(rems(11. / 16.))
            .text_color(rgb(theme.subtext()));
        // A row holds its place in the history, not a copy of the query: the
        // list is drawn on every hover, and the text is looked up on a click.
        let count = self.history.len();
        for (number, sql) in self.history.iter().rev().enumerate() {
            let at = count - 1 - number;
            let line: String = sql
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(HISTORY_LINE)
                .collect();
            list = list.child(
                div()
                    .id(("databases-history", number))
                    .px(px(6.))
                    .py(px(2.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .cursor_pointer()
                    .hover(|row| row.bg(rgb(theme.active)))
                    .child(line)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let (Some(input), Some(text)) = (&this.query, this.history.get(at)) {
                            let text = text.clone();
                            input.update(cx, |input, cx| input.set_text_selected(&text, cx));
                        }
                        cx.notify();
                    })),
            );
        }
        Some(list)
    }

    /// The last answer from `connection`, if the last request was its.
    pub(super) fn answer_view(
        &self,
        index: usize,
        connection: &Connection,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let shown = self
            .shown
            .as_ref()
            .filter(|shown| shown.id == connection.id)?;
        let theme = &self.theme;
        let line = |text: String, color: u32| {
            div()
                .debug_selector(move || format!("databases-answer-{index}"))
                .py(px(4.))
                .text_size(rems(11. / 16.))
                .text_color(rgb(color))
                .child(format!("{} \u{b7} {text}", shown.title))
        };
        let answer = match &shown.outcome {
            None => return Some(line(tr("Running…").to_owned(), theme.subtext())),
            Some(Err(error)) => return Some(line(error.clone(), theme.danger())),
            Some(Ok(answer)) => answer,
        };
        let ms = answer.elapsed.as_millis().to_string();
        let mut status = if shown.ping {
            trf("connected in {} ms", &[&ms])
        } else if answer.columns.is_empty() {
            trf("done in {} ms, nothing returned", &[&ms])
        } else {
            trf("{} rows in {} ms", &[&answer.rows.len().to_string(), &ms])
        };
        if answer.truncated || answer.rows.len() > DRAWN_ROWS {
            status.push_str(&format!(
                " \u{b7} {}",
                trf(
                    "showing the first {}",
                    &[&answer.rows.len().min(DRAWN_ROWS).to_string()]
                )
            ));
        }
        if answer.columns.len() > DRAWN_COLUMNS {
            status.push_str(&format!(
                " \u{b7} {}",
                trf(
                    "showing the first {} columns",
                    &[&DRAWN_COLUMNS.to_string()]
                )
            ));
        }
        let mut block = div().flex().flex_col().child(line(status, theme.subtext()));
        if shown.ping || answer.columns.is_empty() {
            return Some(block);
        }
        let cells = |row: &[String], header: bool| {
            div()
                .flex()
                .children(row.iter().take(DRAWN_COLUMNS).map(|text| {
                    div()
                        .flex_none()
                        .w(px(CELL_WIDTH))
                        .px(px(6.))
                        .py(px(2.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .when(header, |cell| cell.font_weight(FontWeight::SEMIBOLD))
                        .child(text.clone())
                }))
        };
        let mut grid = div()
            .id(("databases-grid", index))
            .debug_selector(move || format!("databases-grid-{index}"))
            .max_h(px(320.))
            .overflow_scroll()
            .text_size(rems(11. / 16.))
            .text_color(rgb(theme.foreground))
            .rounded(px(crate::config::corners::control()))
            .bg(rgb(theme.surface))
            .child(
                cells(&answer.columns, true)
                    .border_b_1()
                    .border_color(rgb(theme.active)),
            );
        let kind = connection.kind;
        for (number, row) in answer.rows.iter().take(DRAWN_ROWS).enumerate() {
            let target = shown.targets.get(number).cloned();
            grid = grid.child(
                cells(row, false)
                    .id(("databases-grid-row", number))
                    .when_some(target, |row, (schema, table)| {
                        // A table's row shows its first rows when clicked.
                        row.cursor_pointer()
                            .hover(|row| row.bg(rgb(theme.active)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.asking() {
                                    return;
                                }
                                let Some(sql) = query::preview(kind, &schema, &table) else {
                                    return;
                                };
                                if let Some(input) = &this.query {
                                    input.update(cx, |input, cx| input.set_text_selected(&sql, cx));
                                }
                                this.run_typed(cx);
                            }))
                    }),
            );
        }
        block = block.child(grid);
        Some(block)
    }
}
