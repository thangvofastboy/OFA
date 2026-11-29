//! What a removal run reports: progress, bytes freed, and what was left.

use super::{Item, Skipped, WorkspaceJob};
use herdr_client::protocol::ClientShellSnapshot;

/// What the removal thread tells as it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Message {
    /// `item` is about to go: `done` of `total`.
    Next {
        done: usize,
        item: Item,
        total: usize,
    },
    /// A program started for `item`, with `command` its line, or `None`
    /// once it returned.
    Running { command: Option<String>, item: Item },
}

/// Which item is going, `done` of `total`, and the program it runs now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Progress {
    pub(crate) command: Option<String>,
    pub(crate) done: usize,
    pub(crate) item: Item,
    pub(crate) total: usize,
}

impl Progress {
    /// `latest` once `message` arrives. A command belongs to the item it
    /// runs for, so one for any other item, or before any, is dropped.
    pub(crate) fn follow(latest: &mut Option<Self>, message: Message) {
        match message {
            Message::Next { done, item, total } => {
                *latest = Some(Self {
                    command: None,
                    done,
                    item,
                    total,
                });
            }
            Message::Running { command, item } => {
                if let Some(step) = latest.as_mut().filter(|step| step.item == item) {
                    step.command = command;
                }
            }
        }
    }
}

/// `program` and `args` as one line to show, quoting an argument the way a
/// POSIX shell would read it back once it holds more than plain characters.
pub(in crate::cleanup) fn command_line(
    program: &str,
    args: impl IntoIterator<Item = impl AsRef<str>>,
) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./:=@%+,".contains(c);
    let mut line = program.to_owned();
    for arg in args {
        let arg = arg.as_ref();
        line.push(' ');
        if !arg.is_empty() && arg.chars().all(plain) {
            line.push_str(arg);
        } else {
            line.push('\'');
            line.push_str(&arg.replace('\'', r"'\''"));
            line.push('\'');
        }
    }
    line
}

/// Bytes removed. Not `exact` when a size was a lower bound or unknown, or
/// came from Docker, whose images share layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Freed {
    pub(crate) bytes: u64,
    pub(crate) exact: bool,
}

impl Default for Freed {
    fn default() -> Self {
        Self {
            bytes: 0,
            exact: true,
        }
    }
}

impl Freed {
    pub(in crate::cleanup) fn add(&mut self, bytes: Option<u64>, exact: bool) {
        self.bytes = self.bytes.saturating_add(bytes.unwrap_or_default());
        self.exact &= exact && bytes.is_some();
    }
}

#[derive(Debug, Default)]
pub(crate) struct Outcome {
    pub(crate) done: Vec<Item>,
    /// What `done` freed; workspace worktrees are never counted here.
    pub(crate) freed: Freed,
    pub(crate) skipped: Vec<Skipped>,
    /// Workspace worktrees still to send, in selection order, one at a
    /// time: each through [`probe_workspace`] and then the window's
    /// `request_cleanup_removal`.
    pub(crate) workspaces: Vec<WorkspaceJob>,
}

/// A `worktree.remove` the daemon was asked for. Queued is not done: the
/// workspace is removed once [`confirmed`] says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Requested {
    pub(crate) boot_id: String,
    /// Selection epoch and connection generation: request IDs restart with
    /// each connection.
    pub(crate) connection: (u64, u64),
    pub(crate) item: Item,
    /// The request's ID, which the daemon's answer carries.
    pub(crate) request: String,
    pub(crate) workspace: String,
}

/// Whether `snapshot` shows the request done: `Some(true)` once the
/// workspace is gone, `Some(false)` while it is there, and `None` under
/// another daemon boot, whose workspace IDs say nothing about this one.
pub(crate) fn confirmed(requested: &Requested, snapshot: &ClientShellSnapshot) -> Option<bool> {
    (snapshot.boot_id == requested.boot_id).then(|| {
        !snapshot
            .workspaces
            .iter()
            .any(|workspace| workspace.workspace_id == requested.workspace)
    })
}
