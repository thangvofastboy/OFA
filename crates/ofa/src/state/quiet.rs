//! Which parts of a snapshot the cached sidebar reads, so a snapshot that
//! changes only elsewhere repaints the terminal alone. A plugin's spinner
//! token or an agent's animated terminal title changes several times a
//! second while it works; rebuilding the sidebar for each costs CPU and
//! shows nothing new.
use herdr_client::protocol::ClientShellSnapshot;
use std::collections::BTreeSet;

/// Agent token keys the status bar shows whatever the sidebar does.
const ALWAYS_READ: [&str; 2] = ["effort", "model"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum SidebarReads {
    /// Unknown: every field counts, so no change is quiet.
    #[default]
    Everything,
    /// Agent token keys the sidebar's rows show, and which terminal title
    /// they show. Every other field still counts.
    Agents {
        tokens: BTreeSet<String>,
        titles: Titles,
    },
}

/// Which of an agent's terminal titles the sidebar draws. Ordered by how much
/// they read, so the rows' needs combine with `max`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Titles {
    /// Neither: a title changing is quiet.
    #[default]
    None,
    /// Claude Code agents' stripped titles only, for the session title
    /// setting, which draws nothing for other agents.
    ClaudeStripped,
    /// Only the stripped title. The raw one leads with a status glyph Claude
    /// Code swaps as it works, which changes nothing drawn here.
    Stripped,
    /// The raw title, glyph included, so every change counts.
    Raw,
}

impl SidebarReads {
    /// Whether `old` and `new` differ only in what nothing cached draws.
    pub(crate) fn quiet(&self, old: &ClientShellSnapshot, new: &ClientShellSnapshot) -> bool {
        let Self::Agents { tokens, titles } = self else {
            return false;
        };
        if old.agents.len() != new.agents.len() {
            return false;
        }
        let shown = |snapshot: &ClientShellSnapshot| {
            let mut snapshot = snapshot.clone();
            // The projection fence: the surface is checked against it on its
            // own, as the root view draws it every frame.
            snapshot.revision = 0;
            for agent in &mut snapshot.agents {
                agent
                    .tokens
                    .retain(|(key, _)| ALWAYS_READ.contains(&key.as_str()) || tokens.contains(key));
                match titles {
                    Titles::None => {
                        agent.terminal_title = None;
                        agent.terminal_title_stripped = None;
                    }
                    Titles::ClaudeStripped => {
                        agent.terminal_title = None;
                        if agent.agent.as_deref() != Some("claude") {
                            agent.terminal_title_stripped = None;
                        }
                    }
                    Titles::Stripped => agent.terminal_title = None,
                    Titles::Raw => {}
                }
            }
            snapshot
        };
        shown(old) == shown(new)
    }
}
