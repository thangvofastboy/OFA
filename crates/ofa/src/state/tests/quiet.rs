//! A snapshot that changes only in what the cached sidebar does not show
//! repaints the terminal alone, as a plugin's spinner token does every
//! quarter second while an agent works.

use super::*;
use crate::state::quiet::{SidebarReads, Titles};
use herdr_client::protocol::AgentStatus;
use std::collections::BTreeSet;

fn snapshot() -> ClientShellSnapshot {
    let mut snapshot = crate::sidebar::layout_tests::snapshot(2);
    snapshot.agents[0].tokens = vec![
        ("hs_working".into(), "⠋".into()),
        ("model".into(), "opus".into()),
    ];
    snapshot.agents[0].terminal_title = Some("✳ Working".into());
    snapshot
}

fn hidden() -> SidebarReads {
    SidebarReads::Agents {
        tokens: BTreeSet::new(),
        titles: Titles::None,
    }
}

#[test]
fn a_hidden_token_or_title_changing_is_quiet() {
    let old = snapshot();
    let mut new = old.clone();
    new.revision += 1;
    new.agents[0].tokens[0].1 = "⠙".into();
    new.agents[0].terminal_title = Some("✻ Working".into());
    assert!(hidden().quiet(&old, &new));
}

#[test]
fn what_the_sidebar_or_status_bar_shows_is_never_quiet() {
    let old = snapshot();
    let mut model = old.clone();
    model.agents[0].tokens[1].1 = "sonnet".into();
    assert!(
        !hidden().quiet(&old, &model),
        "the status bar shows the model"
    );
    let mut status = old.clone();
    status.agents[0].agent_status = AgentStatus::Blocked;
    assert!(!hidden().quiet(&old, &status));
    let mut spinner = old.clone();
    spinner.agents[0].tokens[0].1 = "⠙".into();
    let shown = SidebarReads::Agents {
        tokens: BTreeSet::from(["hs_working".to_owned()]),
        titles: Titles::None,
    };
    assert!(!shown.quiet(&old, &spinner), "a configured row shows it");
    let titled = SidebarReads::Agents {
        tokens: BTreeSet::new(),
        titles: Titles::Raw,
    };
    let mut title = old.clone();
    title.agents[0].terminal_title = Some("✻ Working".into());
    assert!(!titled.quiet(&old, &title));
}

#[test]
fn nothing_is_quiet_when_the_reads_are_unknown() {
    let old = snapshot();
    let mut new = old.clone();
    new.agents[0].tokens[0].1 = "⠙".into();
    assert!(!SidebarReads::Everything.quiet(&old, &new));
}
