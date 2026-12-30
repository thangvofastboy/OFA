//! The calls the HTTP threads queue for the UI thread, what it answers, and
//! [`run`], which answers one of them there.
use super::super::{
    api::{ClaudeAnswer, ClaudeCall, ClaudeFailure, Failure, Image},
    cleanup, desk, devloop,
    pane_attach::Attachable,
    peek::{Entry, Resolved},
    phone_profiles::{self, Target},
    pr::{self, LogSource, MergePlan},
    screen, tasks,
    terminal::{Input, Screen},
};
use crate::{
    agent_prompt::{Choose, Prompt},
    cleanup::{AiCandidate, PhoneRefusal, PhoneRequest, ScanRef},
    controls::Command,
    housekeeping::{Trigger, run::RunId, state::SkipReason},
    navigation::OwnedNavigationTarget,
    pull_request::{Input as PrInput, MergeMethod},
};
use gpui::App;
use serde_json::Value;
use std::path::PathBuf;

pub(in crate::remote) enum Op {
    Agents,
    AskCleanup,
    Attachable,
    /// Stops the automatic run of that id, in whichever window holds it.
    AutoCleanupCancel(RunId),
    /// Starts the schedule's clean up now, for the phone of that device id.
    AutoCleanupRun(String),
    /// Looks for junk processes now, for the phone of that device id.
    JunkCleanupRun(String),
    Checkout,
    /// One step of typing a catalog command into a Claude pane.
    Claude(ClaudeCall),
    /// Answers the menu the pane waits on, after reading it again.
    Choose {
        choose: Choose,
        pane: String,
    },
    CleanupAiCandidates,
    CleanupCancel(ScanRef),
    CleanupRemove(PhoneRequest),
    CleanupView,
    Click {
        row: u16,
        offset: u32,
        text: String,
        revision: String,
        pane_only: bool,
    },
    CreateTab {
        name: Option<String>,
    },
    Decide {
        ids: Vec<i64>,
        approve: bool,
    },
    DevLoop(devloop::Op),
    Favorite {
        favorite: bool,
        host: Option<String>,
        pane: String,
    },
    Focus {
        host: Option<String>,
        target: OwnedNavigationTarget,
    },
    Overview,
    Queue,
    PasteFile {
        path: PathBuf,
        pane: Option<String>,
    },
    /// Where the agents a phone's grid shows are read.
    Peek(Vec<Entry>),
    /// The folders this machine's own panes are in, for a relayed `--repo`.
    OpenFolders,
    /// A remote confirm's target and text, when a device asks for a ticket.
    ResolveConfirm(crate::control::Action),
    /// A redeemed remote confirm, run once its target is found unchanged.
    RunConfirmed {
        device: String,
        target: crate::remote::confirmed::Confirmed,
    },
    Picture(Image),
    Ports,
    /// Which job check `index` of the phone's list is.
    PrConfirmSource {
        queue: bool,
    },
    PrLog(usize),
    PrTokens,
    /// Checks a phone's merge of the focused pull request.
    PrMerge {
        head: String,
        method: MergeMethod,
    },
    /// Says on the computer that a phone merged, and looks the PR up again.
    PrMerged {
        device: String,
        input: PrInput,
        merged: bool,
        number: u64,
    },
    /// Reads the menu the pane waits on.
    Prompt(String),
    PullRequest,
    RefreshUsage,
    NewWorktree {
        branch: String,
        workspace: String,
    },
    /// Renames a pane, tab or workspace, optionally on that host.
    Rename {
        host: Option<String>,
        id: String,
        name: String,
        what: crate::remote::tab_rename::Renamed,
    },
    Run(Command),
    Screen {
        known: Option<String>,
        pane_only: bool,
    },
    Scroll(i16),
    Stop,
    /// What a phone's task call needs of the window.
    Tasks(tasks::AppCall),
    TypeIn {
        host: Option<String>,
        inputs: Vec<Input>,
        pane: Option<String>,
    },
}

/// What the UI thread answers: JSON for most calls, the terminal for screens.
pub(in crate::remote) enum Answer {
    AiCandidates(Result<(Vec<AiCandidate>, Option<String>), PhoneRefusal>),
    Attachable(Option<Attachable>),
    /// Whether an automatic run of that id was running and asked to stop.
    AutoCancelled(bool),
    /// The automatic run a phone's run now started, or why none did.
    AutoStarted(Result<RunId, SkipReason>),
    /// Whether a phone's junk run now began looking, or why it did not.
    JunkStarted(Result<(), SkipReason>),
    Claude(Result<ClaudeAnswer, ClaudeFailure>),
    /// A remote confirm's target and text, or why there is none.
    Confirm(Result<crate::remote::confirmed::Resolved, crate::remote::confirmed::Unconfirmable>),
    /// Whether a redeemed remote confirm ran.
    RanConfirmed(
        Result<crate::remote::confirmed::Outcome, crate::remote::confirmed::Unconfirmable>,
    ),
    /// Whether a phone's cancel stopped a clean up's countdown.
    Cancelled(Result<(), PhoneRefusal>),
    /// The focused workspace's checkout, when this client may run Git in it.
    Checkout(Option<crate::pull_request::Input>),
    DevLoop(devloop::Answer),
    Json(Value),
    /// The agents list or the overview, with the Claude agents whose
    /// profile the HTTP thread resolves.
    Panes(Value, Vec<Target>),
    Peek(Vec<Resolved>),
    /// The job a phone's log read names, for the HTTP thread to read.
    PrConfirm(
        Result<
            Box<crate::remote::confirmed::git::PrSource>,
            crate::remote::confirmed::Unconfirmable,
        >,
    ),
    PrLog(Result<Box<LogSource>, pr::Error>),
    PrTokens(Option<crate::github::Tokens>),
    /// The merge a phone asked for, checked, for the HTTP thread to send.
    PrMerge(Result<Box<MergePlan>, pr::Error>),
    /// The menu a pane waits on, if it shows one.
    Prompt(Option<Prompt>),
    Screen(Option<Screen>),
    /// Whether a phone's star found its agent.
    Starred(bool),
    /// The countdown's seconds of a phone's clean up, or why it was refused.
    Started(Result<u64, PhoneRefusal>),
    Tasks(tasks::AppAnswer),
}

/// Answers one call on the UI thread.
pub(super) fn run(op: Op, cx: &mut App) -> Result<Answer, Failure> {
    let refused = |text: String| Failure::Refused(text);
    match op {
        Op::Agents => Ok(Answer::Panes(
            crate::autopilot::agents(cx),
            phone_profiles::targets(cx),
        )),
        Op::Overview => {
            let mut overview = crate::autopilot::overview(cx);
            overview["usage"] = screen::usage(cx);
            overview["claude"] = screen::claude(cx);
            overview["context_percent"] = screen::context_percent(cx);
            Ok(Answer::Panes(overview, phone_profiles::targets(cx)))
        }
        Op::Queue => Ok(Answer::Json(crate::autopilot::queue(cx))),
        Op::Decide { ids, approve } => crate::autopilot::decide_waiting(&ids, approve, cx)
            .map(Answer::Json)
            .map_err(refused),
        Op::DevLoop(op) => devloop::run_ui(op, cx).map(Answer::DevLoop),
        Op::Stop => crate::autopilot::stop(cx)
            .map(Answer::Json)
            .map_err(refused),
        Op::Screen { known, pane_only } => {
            screen::screen(cx, known.as_deref(), pane_only).map(Answer::Screen)
        }
        Op::TypeIn {
            inputs, pane: None, ..
        } => screen::type_in(cx, inputs).map(Answer::Json),
        Op::TypeIn {
            host,
            inputs,
            pane: Some(pane),
        } => desk::type_into_on(cx, &pane, inputs, host.as_deref()).map(Answer::Json),
        Op::Focus { host, target } => {
            desk::navigate_on(cx, target, host.as_deref()).map(Answer::Json)
        }
        Op::AskCleanup => desk::ask_cleanup(cx).map(Answer::Json),
        Op::Claude(call) => Ok(Answer::Claude(desk::claude(cx, call))),
        Op::CleanupView => cleanup::read_window(cx).map(Answer::Json),
        Op::CleanupRemove(request) => cleanup::remove_in_window(cx, request).map(Answer::Started),
        Op::CleanupAiCandidates => cleanup::ai_candidates_in_window(cx).map(Answer::AiCandidates),
        Op::CleanupCancel(scan) => cleanup::cancel_in_window(cx, scan).map(Answer::Cancelled),
        Op::AutoCleanupCancel(run) => Ok(Answer::AutoCancelled(
            crate::window::cancel_automatic_cleanup(run, cx),
        )),
        Op::AutoCleanupRun(device_id) => Ok(Answer::AutoStarted(
            crate::window::start_automatic_cleanup(Trigger::PhoneRunNow { device_id }, cx),
        )),
        Op::JunkCleanupRun(device_id) => Ok(Answer::JunkStarted(start_junk(device_id, cx))),
        Op::NewWorktree { branch, workspace } => {
            desk::new_worktree(cx, &workspace, &branch).map(Answer::Json)
        }
        Op::Rename {
            host,
            id,
            name,
            what,
        } => desk::rename_on(cx, what, &id, &name, host.as_deref()).map(Answer::Json),
        Op::Favorite {
            favorite,
            host,
            pane,
        } => Ok(Answer::Starred(crate::autopilot::favorite_on(
            cx,
            &pane,
            host.as_deref(),
            favorite,
        ))),
        Op::Run(command) => desk::run(cx, command).map(Answer::Json),
        Op::CreateTab { name } => desk::create_tab(cx, name.as_deref()).map(Answer::Json),
        Op::Peek(entries) => super::peek::resolve(cx, &entries).map(Answer::Peek),
        Op::Picture(image) => desk::send_image(cx, image).map(Answer::Json),
        Op::Ports => Ok(Answer::Json(screen::ports(cx))),
        Op::ResolveConfirm(action) => Ok(Answer::Confirm(crate::remote::confirmed::resolve(
            action, cx,
        ))),
        Op::RunConfirmed { device, target } => Ok(Answer::RanConfirmed(
            crate::remote::confirmed::run(&target, &device, cx),
        )),
        Op::OpenFolders => Ok(Answer::Json(serde_json::json!(
            crate::window::local_pane_folders(cx)
        ))),
        Op::Prompt(pane) => screen::prompt(cx, &pane).map(Answer::Prompt),
        Op::Choose { choose, pane } => screen::choose(cx, &pane, choose).map(Answer::Json),
        Op::PullRequest => Ok(Answer::Json(pr::read(cx))),
        Op::PrConfirmSource { queue } => Ok(Answer::PrConfirm(
            pr::confirm_source(cx, queue).map(Box::new),
        )),
        Op::PrLog(index) => Ok(Answer::PrLog(pr::log_source(cx, index).map(Box::new))),
        Op::PrTokens => Ok(Answer::PrTokens(pr::tokens(cx))),
        Op::PrMerge { head, method } => Ok(Answer::PrMerge(
            pr::merge_plan(cx, &head, method).map(Box::new),
        )),
        Op::PrMerged {
            device,
            input,
            merged,
            number,
        } => {
            pr::announce(cx, &device, input, merged, number);
            Ok(Answer::Json(Value::Null))
        }
        Op::Checkout => Ok(Answer::Checkout(screen::checkout(cx))),
        Op::Attachable => Ok(Answer::Attachable(screen::attachable(cx))),
        Op::PasteFile { path, pane } => desk::paste_file(cx, path, pane).map(Answer::Json),
        Op::Scroll(lines) => screen::scroll(cx, lines).map(Answer::Json),
        Op::Click {
            row,
            offset,
            text,
            revision,
            pane_only,
        } => screen::click(cx, row, offset, &text, &revision, pane_only)
            .map(|clicked| Answer::Json(screen::click_answer(clicked))),
        Op::RefreshUsage => screen::refresh_usage(cx).map(Answer::Json),
        Op::Tasks(op) => tasks::on_app(cx, op).map(Answer::Tasks),
    }
}

/// Starts a junk run for the phone of `device_id`; another platform has none.
#[cfg(target_os = "linux")]
fn start_junk(device_id: String, cx: &mut App) -> Result<(), SkipReason> {
    crate::window::start_junk_run(Trigger::PhoneRunNow { device_id }, cx)
}

#[cfg(not(target_os = "linux"))]
fn start_junk(_: String, _: &mut App) -> Result<(), SkipReason> {
    Err(SkipReason::Unsupported)
}
