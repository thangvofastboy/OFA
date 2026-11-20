//! A connection's terminal tab: its values in the tab's environment and the
//! kind's fixed line typed into it (see `launch`), opened through
//! `crate::tool_tab`.

use super::{Connection, Error, launch};
use crate::{HerdrWindow, tool_tab::Kind};
use gpui::Context;
use std::path::{Path, PathBuf};

impl HerdrWindow {
    /// Reads `connection`'s password from the keyring on a worker, then opens
    /// its tab. Without a keyring, or with no password saved, the client
    /// opens anyway and asks for one itself.
    pub(crate) fn start_database(
        &mut self,
        connection: Connection,
        file: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let id = connection.id.clone();
        let read = cx
            .background_executor()
            .spawn(async move { super::secret::get(&id).ok().flatten() });
        cx.spawn(async move |this, cx| {
            let password = read.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) =
                    this.open_database(&connection, password.as_deref(), file.as_deref())
                {
                    this.database_failed(error, cx);
                }
            });
        })
        .detach();
    }

    /// Opens saved connection `id`, read with its password from this app's
    /// own file and keyring on a worker, never from the caller that asked.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn start_saved_database(&mut self, id: String, cx: &mut Context<Self>) {
        let read = cx.background_executor().spawn(async move {
            let connection = super::store::load(&super::store::path()?)?
                .into_iter()
                .find(|connection| connection.id == id)
                .ok_or(Error::NotFound(id))?;
            let password = super::secret::get(&connection.id).ok().flatten();
            Ok::<_, Error>((connection, password))
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                let opened = read
                    .map_err(crate::Error::from)
                    .and_then(|(connection, password)| {
                        this.open_database(&connection, password.as_deref(), None)
                    });
                if let Err(error) = opened {
                    this.database_failed(error, cx);
                }
            });
        })
        .detach();
    }

    /// Opens `connection`'s client in a new tab of the focused workspace,
    /// with `file` fed into it when given. `password` was read from the
    /// keyring off the UI thread. A SQLite file and a SQL file are on this
    /// machine, so neither opens on a remote host.
    pub(crate) fn open_database(
        &mut self,
        connection: &Connection,
        password: Option<&str>,
        file: Option<&Path>,
    ) -> crate::Result<()> {
        // Busy first, as before the opener moved: a tab already opening says
        // so whatever is wrong with this one.
        if self.tool_tab.is_some() {
            return Err(crate::tool_tab::Error::Busy.into());
        }
        if (file.is_some() || connection.kind.is_file()) && self.selected_is_remote() {
            return Err(Error::Remote.into());
        }
        connection.validate()?;
        self.open_command_tab(
            Kind::Database,
            &connection.name,
            launch::env(connection, password, file),
            launch::line(connection.kind, file.is_some()),
        )
    }

    fn database_failed(&mut self, error: crate::Error, cx: &mut Context<Self>) {
        self.tool_tab_failed(Kind::Database, error, cx);
    }
}
