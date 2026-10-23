//! The minimap's scan: the rows of a pane's scrollback where "error" appears,
//! found one match at a time through `pane.copy_search`, so the strip beside
//! the pane can mark them. A scan runs only when asked, stops at `CAP` rows,
//! and is dropped when the focus moves to another pane.

use herdr_client::{
    Error,
    scrollback::{
        CopySearchParams, CopySearchResult, ScrollbackResponse, SearchDirection, TextPoint,
        TextRange,
    },
};

#[cfg(test)]
mod tests;

/// Rows marked at most; a scan that reaches it says so.
pub(crate) const CAP: usize = 200;
pub(crate) const QUERY: &str = "error";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    /// Every match was found.
    Finished,
    /// `CAP` rows were found; more may exist.
    Capped,
    /// The scan could not finish, with why.
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Phase {
    #[default]
    Idle,
    Scanning,
    Done(Stop),
}

#[derive(Debug, Default)]
pub(crate) struct Scan {
    boot_id: String,
    pane_id: String,
    revision: u64,
    /// Ascending, one per row.
    rows: Vec<u32>,
    /// The last match found; the next search starts after it.
    last: Option<TextRange>,
    pending: Option<String>,
    phase: Phase,
}

impl Scan {
    /// Starts a scan of `pane_id` as it was at `revision`.
    pub(crate) fn start(&mut self, boot_id: &str, pane_id: &str, revision: u64) {
        *self = Self {
            boot_id: boot_id.to_owned(),
            pane_id: pane_id.to_owned(),
            revision,
            phase: Phase::Scanning,
            ..Self::default()
        };
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn boot_id(&self) -> &str {
        &self.boot_id
    }

    pub(crate) fn pane_id(&self) -> &str {
        &self.pane_id
    }

    pub(crate) fn rows(&self) -> &[u32] {
        &self.rows
    }

    pub(crate) fn phase(&self) -> &Phase {
        &self.phase
    }

    pub(crate) fn pending(&self) -> Option<&str> {
        self.pending.as_deref()
    }

    /// The next search to send, when one is due.
    pub(crate) fn request(&self) -> Option<CopySearchParams> {
        if self.phase != Phase::Scanning || self.pending.is_some() {
            return None;
        }
        Some(CopySearchParams {
            pane_id: self.pane_id.clone(),
            query: QUERY.to_owned(),
            direction: SearchDirection::Forward,
            cursor: TextPoint::default(),
            content_revision: self.revision,
            previous: self.last,
        })
    }

    pub(crate) fn sent(&mut self, request: String) {
        self.pending = Some(request);
    }

    /// Records a send that did not go out. A full queue is retried on the next
    /// tick; any other failure ends the scan.
    pub(crate) fn send_failed(&mut self, error: &Error) {
        if !matches!(error, Error::Full) {
            self.phase = Phase::Done(Stop::Failed(error.to_string()));
        }
    }

    /// Takes the answer to `request`. Returns false for a request this scan
    /// did not send.
    pub(crate) fn answer(
        &mut self,
        request: &str,
        answer: herdr_client::Result<ScrollbackResponse>,
    ) -> bool {
        if self.pending.as_deref() != Some(request) {
            return false;
        }
        self.pending = None;
        match answer {
            Ok(ScrollbackResponse::PaneCopySearch(found)) => self.found(found),
            Ok(_) => self.fail(Error::ResponseType),
            Err(error) => self.fail(error),
        }
        true
    }

    fn fail(&mut self, error: Error) {
        self.phase = Phase::Done(Stop::Failed(error.to_string()));
    }

    fn found(&mut self, found: CopySearchResult) {
        if found.pane_id != self.pane_id {
            return;
        }
        let Some(range) = found.current_match() else {
            self.phase = Phase::Done(Stop::Finished);
            return;
        };
        // A forward search with nothing left wraps to the top; a match that
        // does not start after the last one is that wrap.
        if self.last.is_some_and(|last| range.start <= last.start) {
            self.phase = Phase::Done(Stop::Finished);
            return;
        }
        if self.rows.last() != Some(&range.start.row) {
            self.rows.push(range.start.row);
        }
        self.last = Some(range);
        if self.rows.len() >= CAP {
            self.phase = Phase::Done(Stop::Capped);
        }
    }
}

/// Where `row` sits along a strip, from 0 at the top to 1 at the bottom of a
/// scrollback `total` rows long.
pub(crate) fn fraction(row: u32, total: u64) -> f32 {
    if total == 0 {
        return 0.;
    }
    (row as f32 / total as f32).clamp(0., 1.)
}
