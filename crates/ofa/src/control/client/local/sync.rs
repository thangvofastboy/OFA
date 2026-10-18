//! `sync status`, answered from the environment and the company folder,
//! never the network or the key; `sync open` asks the running app for its
//! sync window, where a push or pull is confirmed.
use super::Output;
use crate::{
    cli::control::SyncCommand,
    config_sync::Remote,
    control::{
        client::Context,
        protocol::{Request, work::WorkOp},
    },
};
use serde_json::json;

pub(in crate::control::client) fn sync(
    command: SyncCommand,
    context: &Context,
) -> crate::Result<Output> {
    match command {
        SyncCommand::Open => context.act(Request::Work, WorkOp::SyncOpen),
        SyncCommand::Status => {
            let host = Remote::from_env().ok().map(|remote| remote.host());
            let files = crate::company::directory()
                .ok()
                .and_then(|dir| crate::config_sync::local_entries(&dir).ok())
                .map_or(0, |entries| entries.len());
            let text = match &host {
                Some(host) => format!("Sync is set up for {host}; {files} company files here"),
                None => "Sync is not set up: set OFA_SUPABASE_URL and OFA_SUPABASE_KEY".to_owned(),
            };
            Output::data(
                text,
                &json!({ "configured": host.is_some(), "host": host, "files": files }),
            )
        }
    }
}
