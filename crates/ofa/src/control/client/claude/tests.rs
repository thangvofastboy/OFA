#![allow(clippy::unwrap_used)]
use super::text::status;
use crate::{
    claude_session::{connectors::Scope, context::Unusable},
    control::protocol::claude::{Breakdown, FoundBy, Profile, Status, WindowSize},
};

mod activity;

fn base() -> Status {
    Status {
        breakdown: Breakdown::Split {
            estimated: true,
            memory: 1_200,
            messages: 40_000,
            skills: 800,
            system_and_tools: 14_000,
        },
        connectors: Vec::new(),
        connectors_omitted: 0,
        found_by: None,
        free: Some(900_000),
        autocompact: Some(33_000),
        memory_files: 3,
        model: "claude-opus-5-5".into(),
        notes: Vec::new(),
        pane: "w1:p2".into(),
        profile: Profile::Default,
        skills: 5,
        used: 56_000,
        window: Some(WindowSize {
            inferred: true,
            tokens: 1_000_000,
        }),
    }
}

#[test]
fn estimates_and_an_inferred_window_are_marked() {
    let text = status(&base());
    assert!(text.contains("56.0k used of \u{2265} 1.00M (5%)"), "{text}");
    assert!(text.contains("free \u{2248} 900.0k"), "{text}");
    assert!(text.contains("autocompact buffer \u{2248} 33.0k"), "{text}");
    assert!(text.contains("Breakdown (estimated):"), "{text}");
    assert!(text.contains("Memory files"), "{text}");
    assert!(text.contains("Connectors: none configured"), "{text}");
}

#[test]
fn a_known_window_has_no_lower_bound_mark_and_an_unknown_one_no_percent() {
    let mut known = base();
    known.window = Some(WindowSize {
        inferred: false,
        tokens: 200_000,
    });
    let text = status(&known);
    assert!(text.contains("of 200.0k (28%)"), "{text}");
    assert!(!text.contains('\u{2265}'), "{text}");
    let mut unknown = base();
    unknown.window = None;
    unknown.free = None;
    unknown.autocompact = None;
    let text = status(&unknown);
    assert!(text.contains("56.0k used (window unknown)"), "{text}");
    assert!(!text.contains('%'), "{text}");
}

#[test]
fn an_unusable_baseline_shows_one_total_and_why() {
    let mut whole = base();
    whole.breakdown = Breakdown::Whole {
        reason: Unusable::Compacted,
        total: 56_000,
    };
    let text = status(&whole);
    assert!(
        text.contains("Session so far: 56.0k (no split: the session was compacted)"),
        "{text}"
    );
    assert!(!text.contains("Breakdown"), "{text}");
}

#[test]
fn an_ambiguous_profile_and_a_folder_fallback_are_said() {
    let mut shared = base();
    shared.profile = Profile::Unknown;
    shared.found_by = Some(FoundBy::NewestInFolder);
    shared.notes = vec!["a connector file could not be read".into()];
    let text = status(&shared);
    assert!(
        text.contains("Profile: unknown (shared projects folder)"),
        "{text}"
    );
    assert!(text.contains("(newest session in this folder)"), "{text}");
    assert!(text.contains("Note: a connector file"), "{text}");
}

#[test]
fn connectors_show_name_scope_and_transport_only() {
    use crate::{claude_session::connectors::Transport, control::protocol::claude::ConnectorRow};
    let mut with = base();
    with.connectors = vec![ConnectorRow {
        name: "github".into(),
        scope: Scope::User,
        transport: Transport::Http,
    }];
    with.connectors_omitted = 2;
    let text = status(&with);
    assert!(text.contains("  github  user  http"), "{text}");
    assert!(text.contains("... and 2 more"), "{text}");
}
