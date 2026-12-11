//! Tools that show, keep, or start something, each as its `ofa` CLI command does.
//! Dialog-opening tools (`checkpoint_restore`, `teleport`, `fan_out`) only open OFA's own
//! dialog, where the user confirms or cancels.

use super::{Effect, Spec, integer, string};
use crate::cli::control::{
    BrowserCommand, CheckpointCommand, CodeCommand, ControlCommand, FanOut, FavoriteCommand,
    FileAt, LessonsCommand, NotesCommand, Placement, PortsCommand, PrCommand, ReviewCommand,
    ReviewShows, TabCommand, WindowCommand,
};
use serde_json::json;
use std::path::PathBuf;

/// The longest prompt, note, address, or path.
const LONG_TEXT: usize = 16 * 1024;
const SHORT_TEXT: usize = 1024;
/// The most agents of one kind a fan-out starts.
const MAX_PER_AGENT: u64 = 8;

pub(super) const TOOLS: &[Spec] = &[
    // keep-sorted start
    Spec {
        name: "browser_back",
        title: "Navigate page back",
        description: "Go back one history entry in a page tab.",
        effect: Effect::Changes,
        properties: || json!({ "id": integer("The page tab's id.", 0, u64::MAX) }),
        required: &["id"],
        build: |arguments| {
            Ok(ControlCommand::Browser(BrowserCommand::Back {
                id: arguments.required_number("id", 0..=u64::MAX)?,
            }))
        },
    },
    Spec {
        name: "browser_close",
        title: "Close a page tab",
        description: "Close an OFA browser tab by the id browser_list reports.",
        effect: Effect::Changes,
        properties: || json!({ "id": integer("The page tab's id.", 0, u64::MAX) }),
        required: &["id"],
        build: |arguments| {
            Ok(ControlCommand::Browser(BrowserCommand::Close {
                id: arguments.required_number("id", 0..=u64::MAX)?,
            }))
        },
    },
    Spec {
        name: "browser_forward",
        title: "Navigate page forward",
        description: "Go forward one history entry in a page tab.",
        effect: Effect::Changes,
        properties: || json!({ "id": integer("The page tab's id.", 0, u64::MAX) }),
        required: &["id"],
        build: |arguments| {
            Ok(ControlCommand::Browser(BrowserCommand::Forward {
                id: arguments.required_number("id", 0..=u64::MAX)?,
            }))
        },
    },
    Spec {
        name: "browser_navigate",
        title: "Load another address",
        description: "Load another web address in a page tab, by the id browser_list reports.",
        effect: Effect::Changes,
        properties: || {
            json!({
                "id": integer("The page tab's id.", 0, u64::MAX),
                "url": string("The address to load.", LONG_TEXT),
            })
        },
        required: &["id", "url"],
        build: |arguments| {
            Ok(ControlCommand::Browser(BrowserCommand::Navigate {
                id: arguments.required_number("id", 0..=u64::MAX)?,
                url: arguments.required_text("url", LONG_TEXT)?,
            }))
        },
    },
    Spec {
        name: "browser_open",
        title: "Show a page",
        description: "Show the user a web page or local HTML file in an OFA browser tab. Read notes left on it with browser_feedback.",
        effect: Effect::Changes,
        properties: || {
            json!({
                "target": string("A web address, or a local file's path.", LONG_TEXT),
                "placement": { "type": "string", "enum": ["tab", "beside"], "description": "A tab of the window, or beside the caller's terminal." },
                "focus": { "type": "boolean", "description": "Switch to the new tab when true." },
            })
        },
        required: &["target"],
        build: |arguments| {
            Ok(ControlCommand::Browser(BrowserCommand::Open {
                target: arguments.required_text("target", LONG_TEXT)?,
                placement: arguments.choice(
                    "placement",
                    "tab, beside",
                    |placement| match placement {
                        "tab" => Some(Placement::Tab),
                        "beside" => Some(Placement::Beside),
                        _ => None,
                    },
                )?,
                focus: arguments.flag("focus")?,
                workspace: None,
            }))
        },
    },
    Spec {
        name: "browser_reload",
        title: "Reload pages",
        description: "Reload the page tabs the caller opened after editing local files they show.",
        effect: Effect::Changes,
        properties: super::none,
        required: &[],
        build: |_| Ok(ControlCommand::Browser(BrowserCommand::Reload)),
    },
    Spec {
        name: "checkpoint_create",
        title: "Take a checkpoint",
        description: "Snapshot the files of the caller's checkout now, so they can be compared or restored later.",
        effect: Effect::Changes,
        properties: || json!({ "label": string("Short description of the checkpoint.", SHORT_TEXT) }),
        required: &[],
        build: |arguments| {
            Ok(ControlCommand::Checkpoint(CheckpointCommand::Create {
                label: arguments.text("label", SHORT_TEXT)?,
            }))
        },
    },
    Spec {
        name: "checkpoint_restore",
        title: "Open checkpoint restore dialog",
        description: "Open OFA's checkpoints dialog to review and restore a snapshot; the user confirms in OFA.",
        effect: Effect::Removes,
        properties: || json!({ "id": string("Optional checkpoint id to preselect.", SHORT_TEXT) }),
        required: &[],
        build: |arguments| {
            Ok(ControlCommand::Checkpoint(CheckpointCommand::Restore {
                id: arguments.text("id", SHORT_TEXT)?,
            }))
        },
    },
    Spec {
        name: "code_open",
        title: "Show a file in code viewer",
        description: "Open a local file in a read-only code tab inside OFA, optionally scrolled to line.",
        effect: Effect::Changes,
        properties: || {
            json!({
                "path": string("Path to the file to display.", LONG_TEXT),
                "line": integer("1-based line number to jump to.", 1, u64::from(u32::MAX)),
            })
        },
        required: &["path"],
        build: |arguments| {
            let path = PathBuf::from(arguments.required_text("path", LONG_TEXT)?);
            let line = arguments
                .number("line", 1..=u64::from(u32::MAX))?
                .and_then(|v| u32::try_from(v).ok());
            Ok(ControlCommand::Code(CodeCommand::Open(FileAt {
                path,
                line,
            })))
        },
    },
    Spec {
        name: "fan_out",
        title: "Open fan-out dialog",
        description: "Open OFA's fan-out dialog prefilled with a prompt and agent counts; the user confirms in OFA.",
        effect: Effect::Removes,
        properties: || {
            json!({
                "prompt": string("Prompt sent to each selected agent.", LONG_TEXT),
                "agents": {
                    "type": "array",
                    "description": "Agent kinds and counts, e.g. [{\"kind\":\"claude\",\"count\":2}].",
                    "items": {
                        "type": "object",
                        "properties": {
                            "kind": { "type": "string" },
                            "count": integer("Instances of this agent kind.", 1, MAX_PER_AGENT),
                        },
                        "required": ["kind"],
                        "additionalProperties": false,
                    }
                }
            })
        },
        required: &["prompt"],
        build: |arguments| {
            Ok(ControlCommand::FanOut(FanOut {
                prompt: arguments.required_text("prompt", LONG_TEXT)?,
                agents: arguments.agents("agents", MAX_PER_AGENT)?,
            }))
        },
    },
    Spec {
        name: "favorite_set",
        title: "Pin or unpin favorite agent",
        description: "Star or unstar an agent pane so it stays pinned first in OFA's sidebar and mobile UI.",
        effect: Effect::Changes,
        properties: || {
            json!({
                "favorite": { "type": "boolean", "description": "True to pin, false to unpin." },
                "pane": string("Pane id (default HERDR_PANE_ID).", SHORT_TEXT),
            })
        },
        required: &["favorite"],
        build: |arguments| {
            let favorite = arguments
                .optional_flag("favorite")?
                .ok_or(super::Error::Missing { name: "favorite" })?;
            let pane = arguments.text("pane", SHORT_TEXT)?;
            Ok(ControlCommand::Favorite(FavoriteCommand::Set {
                pane,
                favorite,
            }))
        },
    },
    Spec {
        name: "lessons_add",
        title: "Record a repository lesson",
        description: "Save a durable gotcha, command, or fact into this repository's lessons list.",
        effect: Effect::Changes,
        properties: || {
            json!({
                "text": string("Lesson text to record.", SHORT_TEXT),
                "kind": string("Optional kind: fact, gotcha, command, decision, preference, handoff.", 32),
            })
        },
        required: &["text"],
        build: |arguments| {
            Ok(ControlCommand::Lessons(LessonsCommand::Add {
                repo: None,
                kind: arguments.text("kind", 32)?,
                text: arguments.required_text("text", SHORT_TEXT)?,
            }))
        },
    },
    Spec {
        name: "ports_forward",
        title: "Forward a remote port",
        description: "Forward a listening port of the caller's SSH host to localhost.",
        effect: Effect::Changes,
        properties: || json!({ "port": integer("Port number (1..=65535).", 1, u64::from(u16::MAX)) }),
        required: &["port"],
        build: |arguments| {
            let port = u16::try_from(arguments.required_number("port", 1..=u64::from(u16::MAX))?)
                .unwrap_or(u16::MAX);
            Ok(ControlCommand::Ports(PortsCommand::Forward(port)))
        },
    },
    Spec {
        name: "ports_open",
        title: "Open a port in browser",
        description: "Open localhost:port in an OFA browser tab, forwarding from SSH first if needed.",
        effect: Effect::Changes,
        properties: || json!({ "port": integer("Port number (1..=65535).", 1, u64::from(u16::MAX)) }),
        required: &["port"],
        build: |arguments| {
            let port = u16::try_from(arguments.required_number("port", 1..=u64::from(u16::MAX))?)
                .unwrap_or(u16::MAX);
            Ok(ControlCommand::Ports(PortsCommand::Open(port)))
        },
    },
    Spec {
        name: "ports_unforward",
        title: "Stop port forward",
        description: "Stop forwarding a remote port.",
        effect: Effect::Changes,
        properties: || json!({ "port": integer("Port number (1..=65535).", 1, u64::from(u16::MAX)) }),
        required: &["port"],
        build: |arguments| {
            let port = u16::try_from(arguments.required_number("port", 1..=u64::from(u16::MAX))?)
                .unwrap_or(u16::MAX);
            Ok(ControlCommand::Ports(PortsCommand::Unforward(port)))
        },
    },
    Spec {
        name: "pr_open",
        title: "Open pull request in browser",
        description: "Open the focused workspace's pull request in an OFA browser tab.",
        effect: Effect::Changes,
        properties: super::none,
        required: &[],
        build: |_| Ok(ControlCommand::Pr(PrCommand::Open)),
    },
    Spec {
        name: "review_open",
        title: "Open review tab",
        description: "Open OFA's review diff view for the caller workspace's uncommitted changes.",
        effect: Effect::Changes,
        properties: super::none,
        required: &[],
        build: |_| {
            Ok(ControlCommand::Review(ReviewCommand::Open(
                ReviewShows::Kept,
            )))
        },
    },
    Spec {
        name: "tab_focus",
        title: "Focus an app tab",
        description: "Switch to an OFA app tab by the id tab_list reports.",
        effect: Effect::Changes,
        properties: || json!({ "id": integer("The app tab's id.", 0, u64::MAX) }),
        required: &["id"],
        build: |arguments| {
            Ok(ControlCommand::Tab(TabCommand::Focus {
                id: arguments.required_number("id", 0..=u64::MAX)?,
            }))
        },
    },
    Spec {
        name: "teleport",
        title: "Open teleport dialog",
        description: "Open OFA's teleport dialog to move a linked worktree to another host; the user confirms in OFA.",
        effect: Effect::Removes,
        properties: || {
            json!({
                "host": string("Destination host id or label.", SHORT_TEXT),
                "worktree": string("Optional worktree workspace id.", SHORT_TEXT),
            })
        },
        required: &["host"],
        build: |arguments| {
            Ok(ControlCommand::Teleport {
                host: arguments.required_text("host", SHORT_TEXT)?,
                worktree: arguments.text("worktree", SHORT_TEXT)?,
            })
        },
    },
    Spec {
        name: "window_focus",
        title: "Focus an OFA window",
        description: "Bring an OFA window forward by the id window_list reports.",
        effect: Effect::Changes,
        properties: || json!({ "id": integer("The window's id.", 0, u64::MAX) }),
        required: &["id"],
        build: |arguments| {
            Ok(ControlCommand::Window(WindowCommand::Focus {
                id: arguments.required_number("id", 0..=u64::MAX)?,
            }))
        },
    },
    Spec {
        name: "worktree_note_clear",
        title: "Clear worktree note",
        description: "Remove the note kept on the caller's checkout or focused workspace.",
        effect: Effect::Changes,
        properties: super::none,
        required: &[],
        build: |_| Ok(ControlCommand::Notes(NotesCommand::Clear)),
    },
    Spec {
        name: "worktree_note_set",
        title: "Set worktree note",
        description: "Store a short note on the caller's checkout or focused workspace (up to 500 characters).",
        effect: Effect::Changes,
        properties: || json!({ "text": string("Single-line note text.", SHORT_TEXT) }),
        required: &["text"],
        build: |arguments| {
            Ok(ControlCommand::Notes(NotesCommand::Set(
                arguments.required_text("text", SHORT_TEXT)?,
            )))
        },
    },
    // keep-sorted end
];
