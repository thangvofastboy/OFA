//! The line under an agent's row: its workspace's branch and a Claude
//! agent's session title, each behind its own setting, cleaned for display.
use super::super::agent_extra::agent_extra;
use super::*;

const TITLE: &str = "Xoá run cũ trong ledger";
const BRANCH: &str = "feat/purge-finished-runs";

/// Agent `p0` in workspace `w0`, a Claude agent on `BRANCH` titled `TITLE`.
fn fixture() -> ClientShellSnapshot {
    let mut snapshot = layout_tests::snapshot(2);
    snapshot.workspaces[0].branch = Some(BRANCH.into());
    let agent = &mut snapshot.agents[0];
    agent.terminal_title = Some(format!("✳ {TITLE}"));
    agent.terminal_title_stripped = Some(TITLE.into());
    snapshot
}

fn extra(snapshot: &ClientShellSnapshot, title: bool, branch: bool) -> Option<String> {
    agent_extra(&snapshot.agents[0], snapshot, title, branch)
}

#[test]
fn each_setting_adds_its_part_and_both_share_one_line() {
    let snapshot = fixture();
    assert_eq!(extra(&snapshot, false, false), None);
    assert_eq!(extra(&snapshot, true, false).as_deref(), Some(TITLE));
    assert_eq!(extra(&snapshot, false, true).as_deref(), Some(BRANCH));
    assert_eq!(
        extra(&snapshot, true, true),
        Some(format!("{BRANCH} · {TITLE}"))
    );
}

#[test]
fn other_agents_show_only_the_branch() {
    let mut snapshot = fixture();
    snapshot.agents[0].agent = Some("codex".into());
    snapshot.agents[0].terminal_title_stripped = Some("user@host:~/src".into());
    assert_eq!(extra(&snapshot, true, true).as_deref(), Some(BRANCH));
    snapshot.agents[0].agent = None;
    assert_eq!(extra(&snapshot, true, false), None);
}

#[test]
fn a_workspace_without_a_branch_shows_only_the_title() {
    let mut snapshot = fixture();
    snapshot.workspaces[0].branch = None;
    assert_eq!(extra(&snapshot, true, true).as_deref(), Some(TITLE));
    // An agent whose workspace is gone has no branch either.
    snapshot.agents[0].workspace_id = "missing".into();
    snapshot.workspaces[0].branch = Some(BRANCH.into());
    assert_eq!(extra(&snapshot, false, true), None);
}

#[test]
fn nothing_to_show_is_none() {
    let mut snapshot = fixture();
    snapshot.workspaces[0].branch = None;
    snapshot.agents[0].terminal_title_stripped = None;
    assert_eq!(extra(&snapshot, true, true), None);
    snapshot.agents[0].terminal_title_stripped = Some(" \u{200b}\t ".into());
    snapshot.workspaces[0].branch = Some("   ".into());
    assert_eq!(extra(&snapshot, true, true), None, "blank is nothing");
}

#[test]
fn controls_direction_marks_and_zero_width_characters_are_dropped() {
    let mut snapshot = fixture();
    snapshot.agents[0].terminal_title_stripped =
        Some("\u{1b}[31mFix\u{7} \u{202e}the\u{200b} bug\u{feff}\u{2066}\n".into());
    assert_eq!(
        extra(&snapshot, true, false).as_deref(),
        Some("[31mFix the bug")
    );
    snapshot.workspaces[0].branch = Some("ma\u{200b}in\u{9b}\u{200c}".into());
    assert_eq!(extra(&snapshot, false, true).as_deref(), Some("main"));
}

#[test]
fn long_titles_end_in_an_ellipsis_at_120_characters() {
    let mut snapshot = fixture();
    snapshot.agents[0].terminal_title_stripped = Some("é".repeat(500));
    let shown = extra(&snapshot, true, false).unwrap();
    assert_eq!(shown.chars().count(), 120);
    assert!(shown.ends_with('…'));
    assert_eq!(shown.trim_end_matches('…'), "é".repeat(119));
    let exact = "a".repeat(120);
    snapshot.agents[0].terminal_title_stripped = Some(exact.clone());
    assert_eq!(extra(&snapshot, true, false), Some(exact));
}

fn title(text: &str) -> Option<String> {
    let mut snapshot = fixture();
    snapshot.agents[0].terminal_title_stripped = Some(text.into());
    extra(&snapshot, true, false)
}

#[test]
fn line_breaks_and_tabs_become_one_space() {
    assert_eq!(
        title("\n Fix\nthe\t\tsidebar  \r\n now \t").as_deref(),
        Some("Fix the sidebar now")
    );
}

#[test]
fn the_zero_width_joiner_keeps_emoji_sequences_whole() {
    let coder = "\u{1f469}\u{200d}\u{1f4bb} pairing";
    assert_eq!(title(coder).as_deref(), Some(coder));
}

#[test]
fn the_cut_counts_kept_characters_not_scanned_ones() {
    let shown = title(&format!("{}{}", "\u{7}".repeat(1000), "a".repeat(130))).unwrap();
    assert_eq!(shown, format!("{}…", "a".repeat(119)));
    // A space that would land past the limit is a cut too.
    let shown = title(&format!("{} b", "a".repeat(119))).unwrap();
    assert_eq!(shown, format!("{}…", "a".repeat(119)));
    // Trailing spaces and dropped characters past the limit are not.
    let exact = "a".repeat(120);
    assert_eq!(title(&format!("{exact}  \u{7}\n")), Some(exact));
}

#[test]
fn the_scan_stops_at_its_byte_cap() {
    assert_eq!(title(&format!("{}abc", "\u{7}".repeat(20_000))), None);
    assert_eq!(
        title(&format!("abc{}def", "\u{7}".repeat(20_000))).as_deref(),
        Some("abc…")
    );
}
