//! What the command line asks of the window for `ofa claude`: which daemon
//! to read a pane from, and the drawer. The pane's files are read off the UI
//! thread by the control server; nothing here touches the disk.
use super::claude_drawer::Opened;
use crate::{HerdrWindow, claude_session::require_local};
use gpui::{Context, Window};
use std::path::{Path, PathBuf};

/// Why a request of `ofa claude` is refused before it reads anything.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Refusal {
    #[error("Clean up is running a command as the administrator. Wait for it to finish.")]
    CleanupBusy,
    #[error(
        "This window shows another Herdr session than yours; `ofa window list` shows the others"
    )]
    OtherSession,
    #[error(
        "Claude session details read this computer's files; this window shows another computer"
    )]
    NotLocal,
    #[error("The window's Herdr connection has no socket to ask")]
    NoSocket,
}

impl HerdrWindow {
    /// The client socket of this machine's own session, whose pane the caller
    /// asks about, and the daemon boot the window shows. An SSH window, or one showing another session than the
    /// caller's, is refused: the session's files are this machine's.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn control_claude_daemon(
        &self,
        caller_daemon: Option<&str>,
    ) -> Result<(PathBuf, Option<String>), Refusal> {
        if let Some(daemon) = caller_daemon
            && !self.shows_daemon(Path::new(daemon))
        {
            return Err(Refusal::OtherSession);
        }
        require_local(self.pr_origin().as_ref()).map_err(|_| Refusal::NotLocal)?;
        let socket = self.endpoints[self.selected_endpoint]
            .connection
            .target
            .socket_path()
            .map_err(|_| Refusal::NoSocket)?;
        // The daemon boot the window shows: a launch record counts only for it.
        let boot = self
            .live
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.boot_id.clone());
        Ok((socket, boot))
    }

    /// Opens the Claude session drawer and tells whether one was open
    /// already, which is then left exactly as it is.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn control_open_claude_drawer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<bool, Refusal> {
        match self.open_claude_drawer(window, cx) {
            Opened::AlreadyOpen => Ok(true),
            Opened::Now => Ok(false),
            Opened::NotLocal => Err(Refusal::NotLocal),
            Opened::CleanupBusy => Err(Refusal::CleanupBusy),
        }
    }
}
