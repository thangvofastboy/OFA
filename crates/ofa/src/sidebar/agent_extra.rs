//! The line under an agent's sidebar row that names what it works on: its
//! workspace's git branch and a Claude Code agent's session title, each when
//! its setting is on. Both come from the snapshot the daemon already sent;
//! nothing here reads a file or runs git.

use herdr_client::protocol::{ClientShellAgent, ClientShellSnapshot};

/// Longest part shown, in characters, before it ends in `…`.
const MAX_CHARS: usize = 120;
/// Bytes looked at per part, so a payload of nothing but dropped characters
/// still costs a bounded scan.
const SCAN_BYTES: usize = 16 * 1024;

/// `branch · title`, or whichever of them is on and present, or `None`.
pub(super) fn agent_extra(
    agent: &ClientShellAgent,
    snapshot: &ClientShellSnapshot,
    show_title: bool,
    show_branch: bool,
) -> Option<String> {
    let branch = show_branch
        .then(|| {
            snapshot
                .workspaces
                .iter()
                .find(|workspace| workspace.workspace_id == agent.workspace_id)
        })
        .flatten()
        .and_then(|workspace| workspace.branch.as_deref())
        .and_then(clean);
    // Other agents and shells leave a prompt such as `user@host:~/dir` there.
    let title = (show_title && agent.agent.as_deref() == Some("claude"))
        .then_some(agent.terminal_title_stripped.as_deref())
        .flatten()
        .and_then(clean);
    match (branch, title) {
        (Some(branch), Some(title)) => Some(format!("{branch} · {title}")),
        (branch, title) => branch.or(title),
    }
}

/// Daemon text made safe to draw on one line: line breaks and tabs become
/// spaces, runs of spaces one, control, direction and zero-width characters
/// dropped (the joiner stays, so emoji sequences hold), blank as nothing,
/// and text past `MAX_CHARS` cut to end in `…`. The scan stops once a kept
/// character would not fit, or after `SCAN_BYTES`.
fn clean(text: &str) -> Option<String> {
    let mut kept = String::new();
    let mut count = 0;
    let mut space = false;
    let mut cut = false;
    for (index, c) in text.char_indices() {
        if index >= SCAN_BYTES {
            cut = true;
            break;
        }
        if matches!(c, ' ' | '\t'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            // Leading spaces never show; inner runs show as one.
            space = count > 0;
            continue;
        }
        if crate::notifications::unsafe_char(c) || zero_width(c) {
            continue;
        }
        let needed = usize::from(space) + 1;
        if count + needed > MAX_CHARS {
            cut = true;
            break;
        }
        if space {
            kept.push(' ');
        }
        kept.push(c);
        count += needed;
        space = false;
    }
    if count == 0 {
        return None;
    }
    if cut {
        // Room for the ellipsis within `MAX_CHARS`.
        if count == MAX_CHARS {
            kept.pop();
        }
        kept.truncate(kept.trim_end().len());
        kept.push('…');
    }
    Some(kept)
}

/// Zero-width characters other than the joiner, which emoji sequences need.
fn zero_width(c: char) -> bool {
    matches!(c, '\u{200b}' | '\u{200c}' | '\u{2060}' | '\u{feff}')
}
