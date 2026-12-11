//! Tools that only read what OFA shows or keeps.

use super::{Effect, Spec, integer, none, string};
use crate::cli::control::{
    BrowserCommand, CheckpointCommand, ClaudeCommand, ControlCommand, FavoriteCommand,
    LessonsCommand, MAX_WAIT, NotesCommand, PortsCommand, PrCommand, TabCommand, WindowCommand,
};
use serde_json::json;

/// The longest query, pane id, or checkpoint name.
const SHORT_TEXT: usize = 1024;

pub(super) const TOOLS: &[Spec] = &[
    // keep-sorted start
    Spec {
        name: "browser_feedback",
        title: "Read the user's notes",
        description: "Notes the user sent this agent's Herdr pane from pages, reviews, or terminals, which were not typed into it. Works only when the MCP client runs in a Herdr pane. Waits up to wait_seconds for notes when none are there yet.",
        effect: Effect::Reads,
        properties: || json!({ "wait_seconds": integer("How long to wait for notes; 0 only checks.", 0, MAX_WAIT) }),
        required: &[],
        build: |arguments| {
            Ok(ControlCommand::Feedback {
                wait: arguments.number("wait_seconds", 0..=MAX_WAIT)?.unwrap_or(0),
            })
        },
    },
    Spec {
        name: "browser_list",
        title: "List page tabs",
        description: "The browser tabs OFA's window shows, with their ids, addresses, and titles.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Browser(BrowserCommand::List)),
    },
    Spec {
        name: "browser_text",
        title: "Read a page's text",
        description: "The visible text of a browser tab, by the id browser_list reports.",
        effect: Effect::Reads,
        properties: || json!({ "id": integer("The page tab's id.", 0, u64::MAX) }),
        required: &["id"],
        build: |arguments| {
            Ok(ControlCommand::Browser(BrowserCommand::Text {
                id: arguments.required_number("id", 0..=u64::MAX)?,
            }))
        },
    },
    Spec {
        name: "checkpoint_diff",
        title: "Diff checkpoints",
        description: "What changed between two checkpoints of the caller's checkout, or since one in the working tree.",
        effect: Effect::Reads,
        properties: || {
            json!({
                "from": string("The checkpoint to compare from, as checkpoint_list names it.", SHORT_TEXT),
                "to": string("The checkpoint to compare to; absent, the working tree.", SHORT_TEXT),
            })
        },
        required: &["from"],
        build: |arguments| {
            Ok(ControlCommand::Checkpoint(CheckpointCommand::Diff {
                from: arguments.required_text("from", SHORT_TEXT)?,
                to: arguments.text("to", SHORT_TEXT)?,
            }))
        },
    },
    Spec {
        name: "checkpoint_list",
        title: "List checkpoints",
        description: "Checkpoints of the caller's checkout, newest first.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Checkpoint(CheckpointCommand::List)),
    },
    Spec {
        name: "claude_status",
        title: "Read Claude session info",
        description: "The Claude Code session info of a pane on this machine (model, context use, skills, MCP servers; default the caller's pane).",
        effect: Effect::Reads,
        properties: || json!({ "pane": string("Pane id (default caller's HERDR_PANE_ID).", SHORT_TEXT) }),
        required: &[],
        build: |arguments| {
            Ok(ControlCommand::Claude(ClaudeCommand::Status {
                pane: arguments.text("pane", SHORT_TEXT)?,
            }))
        },
    },
    Spec {
        name: "favorite_status",
        title: "List favorite agent panes",
        description: "Pane IDs currently starred as favorites on the selected host for its active boot.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Favorite(FavoriteCommand::Status)),
    },
    Spec {
        name: "lessons_list",
        title: "List repository lessons",
        description: "Lessons earlier runs learned about the current repository.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Lessons(LessonsCommand::List { repo: None })),
    },
    Spec {
        name: "lessons_search",
        title: "Search repository lessons",
        description: "Find repository lessons matching a text query.",
        effect: Effect::Reads,
        properties: || json!({ "query": string("Words to match against recorded lessons.", SHORT_TEXT) }),
        required: &["query"],
        build: |arguments| {
            Ok(ControlCommand::Lessons(LessonsCommand::Search {
                repo: None,
                query: arguments.required_text("query", SHORT_TEXT)?,
            }))
        },
    },
    Spec {
        name: "notes_get",
        title: "Read worktree note",
        description: "The note kept on the caller's checkout or focused workspace.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Notes(NotesCommand::Get)),
    },
    Spec {
        name: "notes_list",
        title: "List worktree notes",
        description: "Every worktree note kept in OFA, most recently edited first.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Notes(NotesCommand::List)),
    },
    Spec {
        name: "ports_list",
        title: "List listening ports",
        description: "Ports the caller's workspace processes listen on and their forwards.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Ports(PortsCommand::List)),
    },
    Spec {
        name: "pr_checks",
        title: "Read pull request checks",
        description: "Checks of the focused workspace's cached pull request (run names, outcomes, URLs).",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Pr(PrCommand::Checks)),
    },
    Spec {
        name: "pr_comments",
        title: "Read pull request comments",
        description: "Review comments of the focused workspace's pull request.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Pr(PrCommand::Comments)),
    },
    Spec {
        name: "pr_status",
        title: "Read pull request status",
        description: "Status, title, head branch, and review state of the caller workspace's cached PR.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Pr(PrCommand::Status)),
    },
    Spec {
        name: "processes_list",
        title: "List processes in a pane",
        description: "Processes running under a pane (default HERDR_PANE_ID) with CPU and memory.",
        effect: Effect::Reads,
        properties: || json!({ "pane": string("Pane id (default HERDR_PANE_ID).", SHORT_TEXT) }),
        required: &[],
        build: |arguments| {
            Ok(ControlCommand::Processes {
                pane: arguments.text("pane", SHORT_TEXT)?,
            })
        },
    },
    Spec {
        name: "status",
        title: "Read OFA status",
        description: "Whether OFA runs, its version, protocol version, windows, and hosts.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Status),
    },
    Spec {
        name: "system_load",
        title: "Read system load",
        description: "CPU, memory, and disk load sampled for the window's selected host.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::System),
    },
    Spec {
        name: "tab_list",
        title: "List app tabs",
        description: "OFA's own tabs: pages, code, reviews, orchestrator, and Devices.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Tab(TabCommand::List)),
    },
    Spec {
        name: "usage",
        title: "Read AI plan usage",
        description: "Cached AI provider plan quotas on the selected host.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Usage),
    },
    Spec {
        name: "window_list",
        title: "List OFA windows",
        description: "The open OFA windows with their ids for window targeting.",
        effect: Effect::Reads,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Window(WindowCommand::List)),
    },
    // keep-sorted end
];
