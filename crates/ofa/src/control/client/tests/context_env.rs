//! Every `HERDR_*` read and every default folder goes through `Context`, so
//! a relayed command never takes the app's own pane or working directory.
use super::*;
use crate::cli::control::DocsCommand;
use std::{ffi::OsString, sync::Arc};

fn with_env(pairs: &'static [(&'static str, &'static str)]) -> Context {
    Context {
        base_dir: None,
        caller: CallerSource::Env(Arc::new(move |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        })),
        json: false,
        window: Some(3),
    }
}

#[test]
fn an_injected_reader_names_the_pane_and_workspace() {
    let context = with_env(&[
        ("HERDR_PANE_ID", "p7"),
        ("HERDR_WORKSPACE_ID", "w2"),
        ("EMPTY", ""),
    ]);
    assert_eq!(context.env("HERDR_PANE_ID").as_deref(), Some("p7"));
    assert_eq!(context.env("EMPTY"), None);
    let caller = context.caller().unwrap();
    assert_eq!(caller.pane_id.as_deref(), Some("p7"));
    assert_eq!(caller.workspace_id.as_deref(), Some("w2"));
    assert_eq!(caller.daemon_socket, None);
    assert_eq!(caller.window, Some(3));
    let named = context.caller_in(Some("w9".into())).unwrap();
    assert_eq!(named.workspace_id.as_deref(), Some("w9"));
}

#[test]
fn a_relayed_caller_has_no_pane_workspace_or_daemon_of_this_process() {
    let relay = Context::for_relay(None);
    assert_eq!(relay.env("HERDR_PANE_ID"), None);
    assert_eq!(relay.env("PATH"), None);
    let caller = relay.caller().unwrap();
    assert_eq!(caller, Caller::default());
    assert!(relay.json);
    assert!(relay.base_dir().is_err());
}

#[test]
fn a_command_without_repo_works_in_the_contexts_folder_only() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("GUIDE.md"), "# Guide\n\nText.\n").unwrap();
    let outline = || DocsCommand::Outline {
        files: vec!["GUIDE.md".into()],
        repo: None,
    };
    let relay = Context::for_relay(Some(dir.path().to_owned()));
    let output = local::docs(outline(), &relay).unwrap();
    assert!(output.parts().0.contains("Guide"), "{}", output.parts().0);
    // No folder named: refused, never this process's working directory.
    assert!(local::docs(outline(), &Context::for_relay(None)).is_err());
}
