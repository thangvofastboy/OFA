//! Commands this process answers from the app's files and its own code,
//! whether or not OFA runs.
mod assist;
mod autopilot;
mod budget;
mod company;
mod cost;
mod db;
mod diagnostics;
mod digest;
mod discord;
mod docs;
mod gate;
mod guard;
mod lessons;
mod logs;
mod message;
mod notebook;
mod persona;
mod processes;
mod remote;
mod retry;
mod review;
mod routine;
mod search;
mod services;
mod skills;
mod timeline;

use super::Output;
pub(super) use assist::assist;
pub(super) use autopilot::autopilot;
pub(super) use budget::budget;
pub(super) use company::{company, org};
pub(super) use cost::cost;
pub(super) use db::db;
pub(super) use diagnostics::diagnostics;
pub(super) use digest::digest;
pub(super) use discord::discord;
pub(super) use docs::docs;
pub(super) use gate::gate_status;
pub(super) use guard::guard;
pub(super) use lessons::lessons;
pub(super) use logs::logs;
pub(super) use message::message;
pub(super) use notebook::notebook;
pub(super) use persona::persona;
pub(super) use processes::processes;
pub(super) use remote::remote;
#[cfg(test)]
pub(super) use remote::{pair_code, peer_answer, peer_listener_of, peers, reported_client};
pub(super) use retry::retry;
pub(super) use review::verdict;
pub(super) use routine::routine;
pub(super) use search::{code_read, search};
pub(super) use services::{argocd, grafana, k8s};
pub(super) use skills::skills;
pub(super) use timeline::timeline;

/// Every command `run` accepts, with its name and label.
pub(super) fn commands() -> crate::Result<Output> {
    let commands: Vec<_> = crate::controls::COMMANDS
        .iter()
        .map(|info| serde_json::json!({ "name": info.name, "label": info.label }))
        .collect();
    let text = crate::controls::COMMANDS
        .iter()
        .map(|info| format!("{:<28}{}", info.name, info.label))
        .collect::<Vec<_>>()
        .join("\n");
    Output::data(text, &commands)
}
