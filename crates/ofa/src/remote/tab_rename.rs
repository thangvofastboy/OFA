//! Renaming a tab from the phone: the name it may send. The desktop's rename
//! box trims the name and refuses an empty one but sets no limit, so the
//! limit and the control-character refusal are this route's own: a phone
//! cannot put a newline or an escape into a tab strip. Panes and workspaces
//! are renamed the same way, with the same bounds.
use herdr_client::{Method, protocol::ClientShellSnapshot};
use serde_json::Value;

/// What a phone renames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Renamed {
    Pane,
    Tab,
    Workspace,
}

impl Renamed {
    pub(crate) fn method(self) -> Method {
        match self {
            Self::Pane => Method::PaneRename,
            Self::Tab => Method::TabRename,
            Self::Workspace => Method::WorkspaceRename,
        }
    }

    /// The id's key, in the request body and in the daemon's parameters.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Pane => "pane_id",
            Self::Tab => "tab_id",
            Self::Workspace => "workspace_id",
        }
    }

    /// Whether `snapshot` holds the item `id`.
    pub(crate) fn holds(self, snapshot: &ClientShellSnapshot, id: &str) -> bool {
        match self {
            Self::Pane => snapshot.panes.iter().any(|pane| pane.pane_id == id),
            Self::Tab => snapshot.tabs.iter().any(|tab| tab.tab_id == id),
            Self::Workspace => snapshot
                .workspaces
                .iter()
                .any(|workspace| workspace.workspace_id == id),
        }
    }
}

/// The longest tab name, in characters, the phone may send.
pub(super) const MAX_TAB_NAME: usize = 64;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum Error {
    #[error("name must not contain control characters")]
    Control,
    #[error("name must not be empty")]
    Empty,
    #[error("Send {{\"tab_id\", \"name\"}}")]
    Missing,
    #[error("name must be at most 64 characters")]
    TooLong,
}

/// The trimmed name in `value`, the request's `name`.
pub(super) fn name(value: Option<&Value>) -> Result<String, Error> {
    let name = value.and_then(Value::as_str).ok_or(Error::Missing)?.trim();
    if name.is_empty() {
        return Err(Error::Empty);
    }
    if name.chars().any(char::is_control) {
        return Err(Error::Control);
    }
    if name.chars().count() > MAX_TAB_NAME {
        return Err(Error::TooLong);
    }
    Ok(name.to_owned())
}
