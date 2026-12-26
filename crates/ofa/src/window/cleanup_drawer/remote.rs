//! Which device a scan started now runs on. This machine's verified daemon
//! is scanned here; an SSH device is never given this machine's scan, and
//! has its own answer until its scan lands; only WSL and other sockets are
//! not local.
use super::{Failure, HerdrWindow};
use crate::{
    cleanup::{self, RemoteError},
    i18n::trf,
    pull_request::Origin,
};
use herdr_client::protocol::ClientShellSnapshot;

impl HerdrWindow {
    /// The snapshot a local scan started now runs against, or why no scan
    /// starts.
    pub(super) fn cleanup_scan_target(&self) -> Result<&ClientShellSnapshot, Failure> {
        match self.endpoint_origin(self.selected_endpoint) {
            Some(Origin::Ssh(host)) => Err(Failure::Scan(cleanup::Error::Remote(
                RemoteError::Unavailable { host },
            ))),
            // The guard every later step checks: a scan no step could
            // remove for does not start.
            Some(Origin::Local) => self
                .live
                .snapshot
                .as_deref()
                .filter(|_| self.cleanup_pin().is_some())
                .ok_or(Failure::NotLocal),
            None => Err(Failure::NotLocal),
        }
    }
}

impl Failure {
    /// Whether scanning again could end otherwise: not while the window
    /// shows a device the scan does not cover.
    pub(super) fn rescans(&self) -> bool {
        !matches!(
            self,
            Self::NotLocal | Self::Scan(cleanup::Error::Remote(RemoteError::Unavailable { .. }))
        )
    }
}

/// What a failed scan says, in the user's language where the drawer has
/// its own words for it.
pub(super) fn scan_text(error: &cleanup::Error) -> String {
    match error {
        cleanup::Error::Remote(RemoteError::Unavailable { host }) => trf(
            "Clean up on the SSH device {} is not available yet. Switch to this machine's local session.",
            &[host],
        ),
        other => other.to_string(),
    }
}
