// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/mcp/tools/act.rs.
// Changes: the table is rewritten for OFA's commands.
//! Tools that show or keep something, or open OFA's own dialog where the
//! user decides. None of them confirms anything for the user.

use super::{CHECKPOINT_ID, Effect, Error, Spec, checkpoint, integer, none, string};
use crate::cli::control::{
    BrowserCommand, CheckpointCommand, CodeCommand, ControlCommand, FavoriteCommand, FileAt,
    LessonsCommand, MAX_TEXT, NotesCommand, Placement,
};
use crate::lessons::Kind;
use serde_json::json;

/// The longest address, path, host, or pane id.
const SHORT_TEXT: usize = 4096;

pub(super) const TOOLS: &[Spec] = &[
    // keep-sorted start
    Spec {
        name: "browser_open",
        title: "Open a page",
        description: "Show the user a web address or a local HTML file in a browser tab of OFA, in the caller's workspace. Use it to show a preview, a mockup, or an explanation; the user's notes on it come back through browser_feedback.",
        effect: Effect::Changes,
        properties: || {
            json!({
                "target": string("A web address, or a path to a local file.", SHORT_TEXT),
                "focus": { "type": "boolean", "description": "Whether the window switches to the tab; default true." },
                "placement": { "type": "string", "enum": ["tab", "beside"], "description": "A tab of its own, or beside the caller's terminal; absent, chosen by what the page is." },
            })
        },
        required: &["target"],
        build: |arguments| {
            Ok(ControlCommand::Browser(BrowserCommand::Open {
                target: arguments.required_text("target", SHORT_TEXT)?,
                workspace: None,
                focus: arguments.optional_flag("focus")?.unwrap_or(true),
                placement: arguments.choice("placement", "tab, beside", |text| match text {
                    "tab" => Some(Placement::Tab),
                    "beside" => Some(Placement::Beside),
                    _ => None,
                })?,
            }))
        },
    },
    Spec {
        name: "browser_reload",
        title: "Reload the caller's pages",
        description: "Reload the browser tabs this agent's pane opened, after it changed the files they show.",
        effect: Effect::Changes,
        properties: none,
        required: &[],
        build: |_| Ok(ControlCommand::Browser(BrowserCommand::Reload)),
    },
    Spec {
        name: "checkpoint_create",
        title: "Take a checkpoint",
        description: "Snapshot the caller's checkout now, with an optional label, so checkpoint_diff and checkpoint_restore can return to it.",
        effect: Effect::Changes,
        properties: || json!({ "label": string("What the checkpoint is for.", MAX_TEXT) }),
        required: &[],
        build: |arguments| {
            Ok(ControlCommand::Checkpoint(CheckpointCommand::Create {
                label: arguments.text("label", MAX_TEXT)?,
            }))
        },
    },
    Spec {
        name: "checkpoint_restore",
        title: "Ask to restore a checkpoint",
        description: "Open OFA's checkpoints dialog for the caller's checkout, with the checkpoint chosen. Nothing is restored until the user confirms there; the answer only says the dialog opened.",
        effect: Effect::Removes,
        properties: || json!({ "id": string("The checkpoint, as checkpoint_list gives its id; absent, the newest.", CHECKPOINT_ID) }),
        required: &[],
        build: |arguments| {
            Ok(ControlCommand::Checkpoint(CheckpointCommand::Restore {
                id: checkpoint(arguments, "id")?,
            }))
        },
    },
    Spec {
        name: "code_open",
        title: "Show a file",
        description: "Show a file of the caller's checkout in a read-only code tab beside the terminals, at a line if given.",
        effect: Effect::Changes,
        properties: || {
            json!({
                "path": string("The file, absolute or relative to the MCP server's directory.", SHORT_TEXT),
                "line": integer("The line to show, from 1.", 1, u64::from(u32::MAX)),
            })
        },
        required: &["path"],
        build: |arguments| {
            let path = arguments.required_text("path", SHORT_TEXT)?;
            let line = arguments.number("line", 1..=u64::from(u32::MAX))?;
            Ok(ControlCommand::Code(CodeCommand::Open(FileAt {
                path: path.into(),
                line: line.and_then(|line| u32::try_from(line).ok()),
            })))
        },
    },
    Spec {
        name: "favorite_set",
        title: "Star or unstar an agent",
        description: "Star the agent in a Herdr pane (default the caller's own), so OFA's agents panel and the phone list it first, or unstar it.",
        effect: Effect::Changes,
        properties: || {
            json!({
                "favorite": { "type": "boolean", "description": "true stars the agent, false unstars it." },
                "pane": string("The Herdr pane id; absent, the caller's own pane.", SHORT_TEXT),
            })
        },
        required: &["favorite"],
        build: |arguments| {
            let favorite = arguments
                .optional_flag("favorite")?
                .ok_or(Error::Missing { name: "favorite" })?;
            Ok(ControlCommand::Favorite(FavoriteCommand::Set {
                favorite,
                pane: arguments.text("pane", SHORT_TEXT)?,
            }))
        },
    },
    Spec {
        name: "lessons_add",
        title: "Record a lesson",
        description: "Record one short lesson about the repository the MCP server runs in (one line, at most 240 characters), for the next agent; recording it again raises its confidence. Text holding a secret, prompt markup, hidden characters, or an order to ignore instructions is refused.",
        effect: Effect::Changes,
        properties: || {
            let kinds: Vec<_> = Kind::ALL.iter().map(|kind| kind.as_str()).collect();
            json!({
                "text": string("The lesson.", SHORT_TEXT),
                "kind": { "type": "string", "enum": kinds, "description": "What the lesson is; default fact." },
            })
        },
        required: &["text"],
        build: |arguments| {
            Ok(ControlCommand::Lessons(LessonsCommand::Add {
                kind: arguments
                    .choice("kind", Kind::LISTED, Kind::parse)?
                    .unwrap_or_default(),
                repo: None,
                text: arguments.required_text("text", SHORT_TEXT)?,
            }))
        },
    },
    Spec {
        name: "teleport",
        title: "Ask to move a worktree",
        description: "Open OFA's dialog that moves a worktree (default the caller's) to another host. Nothing moves until the user confirms there; the answer only says the dialog opened.",
        effect: Effect::Removes,
        properties: || {
            json!({
                "host": string("The host to move it to, as status lists hosts.", SHORT_TEXT),
                "worktree": string("The worktree's branch or folder; absent, the caller's.", SHORT_TEXT),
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
        name: "worktree_note_set",
        title: "Set the worktree note",
        description: "Keep a note on the caller's worktree, replacing the one there, which OFA shows beside it.",
        effect: Effect::Changes,
        properties: || json!({ "text": string("The note.", MAX_TEXT) }),
        required: &["text"],
        build: |arguments| {
            Ok(ControlCommand::Notes(NotesCommand::Set {
                text: arguments.required_text("text", MAX_TEXT)?,
                workspace: None,
            }))
        },
    },
    // keep-sorted end
];
