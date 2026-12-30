//! With session titles on, the sidebar reads only the stripped terminal
//! title: Claude Code's status glyph changing in the raw one stays quiet,
//! while a new title repaints the sidebar.

use super::*;
use crate::state::quiet::{SidebarReads, Titles};
use std::collections::BTreeSet;

fn snapshot() -> ClientShellSnapshot {
    let mut snapshot = crate::sidebar::layout_tests::snapshot(2);
    snapshot.agents[0].terminal_title = Some("✳ Fix the sidebar".into());
    snapshot.agents[0].terminal_title_stripped = Some("Fix the sidebar".into());
    snapshot
}

fn reads(titles: Titles) -> SidebarReads {
    SidebarReads::Agents {
        tokens: BTreeSet::new(),
        titles,
    }
}

#[test]
fn only_the_glyph_changing_is_quiet_when_the_stripped_title_shows() {
    let old = snapshot();
    let mut glyph = old.clone();
    glyph.agents[0].terminal_title = Some("◐ Fix the sidebar".into());
    assert!(reads(Titles::Stripped).quiet(&old, &glyph));
    assert!(!reads(Titles::Raw).quiet(&old, &glyph));
    assert!(reads(Titles::None).quiet(&old, &glyph));

    let mut title = glyph.clone();
    title.agents[0].terminal_title_stripped = Some("Ship the release".into());
    assert!(!reads(Titles::Stripped).quiet(&old, &title));
    assert!(!reads(Titles::Raw).quiet(&old, &title));
    assert!(reads(Titles::None).quiet(&old, &title));
}

#[test]
fn the_setting_alone_reads_only_claude_agents_titles() {
    let old = snapshot();
    let mut glyph = old.clone();
    glyph.agents[0].terminal_title = Some("◐ Fix the sidebar".into());
    assert!(reads(Titles::ClaudeStripped).quiet(&old, &glyph));
    let mut claude = old.clone();
    claude.agents[0].terminal_title_stripped = Some("Ship the release".into());
    assert!(!reads(Titles::ClaudeStripped).quiet(&old, &claude));

    // Another agent's title is a shell prompt the setting never draws, but a
    // configured `terminal_title_stripped` token draws it.
    let mut shell = old.clone();
    shell.agents[0].agent = Some("codex".into());
    let mut prompt = shell.clone();
    prompt.agents[0].terminal_title_stripped = Some("user@host:~/src".into());
    assert!(reads(Titles::ClaudeStripped).quiet(&shell, &prompt));
    assert!(!reads(Titles::Stripped).quiet(&shell, &prompt));
}

#[test]
fn a_branch_change_is_never_quiet() {
    let old = snapshot();
    let mut new = old.clone();
    new.workspaces[0].branch = Some("feat/other".into());
    assert!(!reads(Titles::None).quiet(&old, &new));
}

fn titles(view: &crate::HerdrWindow) -> Titles {
    match view.sidebar_reads() {
        SidebarReads::Agents { titles, .. } => titles,
        SidebarReads::Everything => panic!("the sidebar always knows its reads"),
    }
}

#[gpui::test]
fn the_sidebar_reads_follow_the_setting_and_configured_tokens(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(crate::sidebar::layout_tests::fixture_window);
    let set = |cx: &mut gpui::VisualTestContext, titles_on: bool, rows: Option<&str>| {
        view.update(cx, |view, _| {
            view.config.show_agent_session_titles = titles_on;
            view.config.usage.inline = true;
            view.config.sidebar_layout.agents = match rows {
                Some(rows) => toml::from_str(rows).unwrap(),
                None => Default::default(),
            };
            titles(view)
        })
    };
    assert_eq!(set(cx, false, None), Titles::None);
    assert_eq!(set(cx, true, None), Titles::ClaudeStripped);
    let raw = r#"rows = [["agent"], ["terminal_title"]]"#;
    assert_eq!(set(cx, false, Some(raw)), Titles::Raw);
    assert_eq!(set(cx, true, Some(raw)), Titles::Raw);
    let stripped = r#"rows = [["agent"], ["terminal_title_stripped"]]"#;
    assert_eq!(set(cx, false, Some(stripped)), Titles::Stripped);
    assert_eq!(set(cx, true, Some(stripped)), Titles::Stripped);
    let both = r#"rows = [["terminal_title_stripped"], ["terminal_title"]]"#;
    assert_eq!(set(cx, false, Some(both)), Titles::Raw);
    let neither = r#"rows = [["agent"], ["state_text"]]"#;
    assert_eq!(set(cx, false, Some(neither)), Titles::None);
}
