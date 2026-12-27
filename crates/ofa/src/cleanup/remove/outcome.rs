//! What a removal run reports: progress, bytes freed, and what was left.

use super::{Item, Skipped, WorkspaceJob};
use crate::cleanup::{Bound, ItemKind, Size, report::FreedByGroup};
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

/// Bytes removed, and which way the count may be off: `at_least` when a
/// size was a lower bound or unknown, `up_to` when it was an upper bound,
/// such as a hard-linked home entry's. Both together mean an estimate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Freed {
    pub(crate) at_least: bool,
    pub(crate) bytes: u64,
    pub(crate) up_to: bool,
}

impl Freed {
    /// What removing an item of `kind` freed, `size` as measured or, when
    /// nothing measured it, as scanned; unknown counts as at least nothing.
    pub(crate) fn of(kind: ItemKind, size: Option<Size>) -> Self {
        let bound = kind.size_bound(size);
        Self {
            at_least: size.is_none() || bound == Some(Bound::AtLeast),
            bytes: size.map_or(0, |size| size.bytes),
            up_to: bound == Some(Bound::UpTo),
        }
    }

    pub(crate) fn add(&mut self, other: Self) {
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.at_least |= other.at_least;
        self.up_to |= other.up_to;
    }

    pub(crate) fn exact(self) -> bool {
        !self.at_least && !self.up_to
    }
}

#[derive(Debug, Default)]
pub(crate) struct Outcome {
    /// What `done` freed per group, as measured.
    pub(crate) by_group: FreedByGroup,
    pub(crate) done: Vec<Item>,
    /// The free KiB in an SSH device's home folder after the run, when its
    /// `df` told; never set for this machine.
    pub(crate) free_kib: Option<u64>,
    /// What `done` freed; workspace worktrees are never counted here.
    pub(crate) freed: Freed,
    pub(crate) skipped: Vec<Skipped>,
    /// Workspace worktrees still to send, in selection order, one at a
    /// time: each through [`probe_workspace`] and then the window's
    /// `request_cleanup_removal`.
    pub(crate) workspaces: Vec<WorkspaceJob>,
}

impl Outcome {
    /// `item` went, freeing `freed`.
    pub(in crate::cleanup) fn record(&mut self, item: Item, freed: Freed) {
        self.freed.add(freed);
        self.by_group.add(item.target(), freed);
        self.done.push(item);
    }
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
