//! A connection's terminal tab: `tab.create` in the focused workspace with
//! the connection's values in its environment, then the kind's fixed line
//! typed into it (see `launch`). One tab opens at a time. The job is fenced by
//! the selection epoch, connection generation and daemon boot it began under,
//! as worktree scripts are, so a reply from a replaced connection never types
//! into a tab.

use super::{Connection, Error, launch};
use crate::{HerdrWindow, NavigationTarget, worktree_scripts::created_tab};
use gpui::Context;
use herdr_client::{Method, protocol::ClientPaneInputEvent};
use std::path::{Path, PathBuf};

/// The tab being opened, and what to type once it is there.
pub(crate) struct Job {
    endpoint: (u64, u64),
    endpoint_id: String,
    boot: String,
    request: String,
    line: &'static str,
}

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
        if self.db_tab.is_some() {
            return Err(Error::Busy.into());
        }
        if (file.is_some() || connection.kind.is_file()) && self.selected_is_remote() {
            return Err(Error::Remote.into());
        }
        connection.validate()?;
        let snapshot = self
            .live
            .snapshot
            .as_ref()
            .ok_or(crate::Error::NotConnected)?;
        let workspace = snapshot
            .focused_workspace_id
            .clone()
            .ok_or(Error::NoWorkspace)?;
        let boot = snapshot.boot_id.clone();
        let env: serde_json::Map<String, serde_json::Value> =
            launch::env(connection, password, file)
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value.into()))
                .collect();
        let params = serde_json::json!({
            "workspace_id": workspace,
            "label": connection.name.trim(),
            "focus": true,
            "env": env,
        });
        let endpoint = &self.endpoints[self.selected_endpoint];
        let request = endpoint
            .connection
            .request_database(&boot, Method::TabCreate, params)?;
        self.db_tab = Some(Job {
            endpoint: (self.selection_epoch, endpoint.generation),
            endpoint_id: endpoint.id.clone(),
            boot,
            request,
            line: launch::line(connection.kind, file.is_some()),
        });
        Ok(())
    }

    /// Whether the open job still belongs to the connection it began under.
    fn database_tab_current(&self) -> bool {
        self.db_tab.as_ref().is_some_and(|job| {
            job.endpoint
                == (
                    self.selection_epoch,
                    self.endpoints[self.selected_endpoint].generation,
                )
                && self.live.status.is_connected()
                && self
                    .live
                    .snapshot
                    .as_ref()
                    .is_some_and(|snapshot| snapshot.boot_id == job.boot)
        })
    }

    /// Runs every frame: once the daemon has made the tab, types the line
    /// into it and shows it. A job from a replaced connection is dropped
    /// without typing anything.
    pub(crate) fn poll_database_tab(&mut self, cx: &mut Context<Self>) {
        let Some(request) = self.db_tab.as_ref().map(|job| job.request.clone()) else {
            return;
        };
        if !self.database_tab_current() {
            self.db_tab = None;
            return self.database_failed(crate::Error::StaleConnection, cx);
        }
        let Some((id, Some(result))) = &self.live.db_response else {
            return;
        };
        if *id != request {
            return;
        }
        let result = result.clone();
        self.live.db_response = None;
        // Cleared from the mailbox too, so later updates do not carry it; a
        // newer request's slot is left alone.
        if let Ok(mut inbox) = self.endpoints[self.selected_endpoint]
            .connection
            .inbox
            .try_lock()
            && inbox
                .db_response
                .as_ref()
                .is_some_and(|(id, _)| *id == request)
        {
            inbox.db_response = None;
        }
        let Some(job) = self.db_tab.take() else {
            return;
        };
        let created = result
            .map_err(|error| Error::Request(error).into())
            .and_then(|response| created_tab(&response));
        let (tab, pane) = match created {
            Ok(created) => created,
            Err(error) => return self.database_failed(error, cx),
        };
        let typed = self.endpoints[self.selected_endpoint]
            .connection
            .handle
            .as_ref()
            .ok_or(crate::Error::NotConnected)
            .and_then(|handle| {
                Ok(handle.send_input(
                    &job.boot,
                    &pane,
                    [
                        ClientPaneInputEvent::TextCommit(job.line.into()),
                        crate::menu::enter_key(),
                    ],
                )?)
            });
        if let Err(error) = typed {
            return self.database_failed(error, cx);
        }
        self.navigate_endpoint(&job.endpoint_id, NavigationTarget::Tab(&tab), cx);
    }

    fn database_failed(&mut self, error: crate::Error, cx: &mut Context<Self>) {
        self.show_flash(
            crate::window::Flash::warning(crate::i18n::trf(
                "The database tab did not open: {}",
                &[&error],
            )),
            cx,
        );
    }
}
