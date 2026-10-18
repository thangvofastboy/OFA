//! The automatic-permission matrix: for each kind of action the app or an
//! agent may take, whether it happens on its own (`auto`), waits for the
//! user (`confirm`), or never happens (`deny`). A company sets levels in
//! `[permissions]`, and a repository may override them in
//! `[repos."<path or remote>".permissions]`; an action neither names keeps
//! its default. Phase 5's `policy::authorize` is what enforces a level.

use crate::i18n::trk;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How much an action may do without the user.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PermissionLevel {
    /// Done on its own and only recorded in the timeline.
    Auto,
    /// Done only after the user confirms it in the app's own dialog.
    Confirm,
    /// Never done.
    Deny,
}

impl PermissionLevel {
    /// The levels in the order the matrix offers them.
    pub(crate) const ALL: [Self; 3] = [Self::Auto, Self::Confirm, Self::Deny];

    /// The word written to the file.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Confirm => "confirm",
            Self::Deny => "deny",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.key() == text)
    }

    /// The English label; show it with `tr`.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Auto => trk("Auto"),
            Self::Confirm => trk("Confirm"),
            Self::Deny => trk("Deny"),
        }
    }
}

/// Declares every action once: its variant, the key written to the file,
/// its safe default, and its English label. The matrix shows them in this
/// order, so the table is not sorted.
macro_rules! actions {
    ($($variant:ident $key:literal $default:ident $label:expr;)*) => {
        /// A kind of action the permission matrix governs.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub(crate) enum Action {
            $($variant,)*
        }

        impl Action {
            /// Every action, in the matrix's order.
            pub(crate) const ALL: &[Self] = &[$(Self::$variant,)*];

            /// The key written to a `[permissions]` table.
            pub(crate) fn key(self) -> &'static str {
                match self {
                    $(Self::$variant => $key,)*
                }
            }

            /// The level an action has when no table names it.
            pub(crate) fn default_level(self) -> PermissionLevel {
                match self {
                    $(Self::$variant => PermissionLevel::$default,)*
                }
            }

            /// The English label; show it with `tr`.
            pub(crate) fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => $label,)*
                }
            }

            /// The matrix row's id.
            pub(crate) fn selector(self) -> &'static str {
                match self {
                    $(Self::$variant => concat!("companies-perm-", $key),)*
                }
            }
        }
    };
}

// Reading and running checks is `auto`; writing anywhere outside the
// worktree, deleting, or spending past the soft budget is `confirm`.
actions! {
    Dispatch "dispatch" Auto trk("Dispatch a task");
    SendPrompt "send_prompt" Auto trk("Send a prompt");
    CreateFixTask "create_fix_task" Auto trk("Create a fix task");
    RunChecks "run_checks" Auto trk("Run the repository's checks");
    RunE2e "run_e2e" Auto trk("Run end-to-end tests");
    RunCodeReview "run_code_review" Auto trk("Run a code review");
    PushBranch "push_branch" Confirm trk("Push a branch");
    OpenPr "open_pr" Confirm trk("Open a pull request");
    Merge "merge" Confirm trk("Merge");
    CloseIssue "close_issue" Confirm trk("Close an issue");
    StopAgent "stop_agent" Auto trk("Stop an agent");
    DeleteWorktree "delete_worktree" Confirm trk("Delete a worktree");
    SpendOverSoftBudget "spend_over_soft_budget" Confirm trk("Spend over the soft budget");
}

impl Action {
    pub(crate) fn parse(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|action| action.key() == key)
    }
}

/// The levels one `[permissions]` table sets; actions it leaves out fall
/// through to the next table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PermissionTable(BTreeMap<Action, PermissionLevel>);

impl PermissionTable {
    pub(crate) fn get(&self, action: Action) -> Option<PermissionLevel> {
        self.0.get(&action).copied()
    }
}

impl FromIterator<(Action, PermissionLevel)> for PermissionTable {
    fn from_iter<I: IntoIterator<Item = (Action, PermissionLevel)>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}
