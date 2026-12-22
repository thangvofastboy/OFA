//! Reviewing the changes an agent made: the focused checkout's uncommitted
//! diff, notes on its lines, and sending them back to the agent the way page
//! annotations go (see `agent_notes`).
mod diff;
pub(crate) mod highlight;
mod notes;
mod phone;
mod view;

pub(crate) use diff::history::Error as HistoryError;
pub(crate) use diff::{Anchor, Revision, Scope, Side};
pub(crate) use notes::{Note as ReviewNote, prompt as review_prompt};
pub(crate) use phone::{changes, changes_in};
pub(crate) use view::{Review, token_colour};
