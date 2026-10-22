//! Terminal session timeline buffer.
//!
//! Stores a bounded rolling window of terminal screen revisions, allowing
//! historical playback and scrubbing through terminal output without
//! interrupting running processes.

#![allow(dead_code)]

/// A recorded frame in the terminal's historical playback.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TimelineFrame {
    pub(crate) revision: String,
    pub(crate) ansi: String,
    pub(crate) cols: u16,
    pub(crate) rows: u16,
}

/// A rolling ring-buffer of recent terminal frames.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub(crate) struct TerminalTimeline {
    capacity: usize,
    frames: Vec<TimelineFrame>,
}

#[allow(dead_code)]
impl TerminalTimeline {
    /// Creates a new timeline holding up to `capacity` frames.
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            frames: Vec::new(),
        }
    }

    /// Records a new frame if the revision has moved.
    pub(crate) fn record(
        &mut self,
        revision: impl Into<String>,
        ansi: impl Into<String>,
        cols: u16,
        rows: u16,
    ) {
        let revision = revision.into();
        if self.frames.last().is_some_and(|f| f.revision == revision) {
            return;
        }
        if self.frames.len() >= self.capacity {
            self.frames.remove(0);
        }
        self.frames.push(TimelineFrame {
            revision,
            ansi: ansi.into(),
            cols,
            rows,
        });
    }

    /// Number of recorded frames currently in the buffer.
    pub(crate) fn len(&self) -> usize {
        self.frames.len()
    }

    /// Whether any frames have been recorded.
    pub(crate) fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Returns the frame at the specified historical index.
    pub(crate) fn frame_at(&self, index: usize) -> Option<&TimelineFrame> {
        self.frames.get(index)
    }

    /// Returns the most recent frame.
    pub(crate) fn latest(&self) -> Option<&TimelineFrame> {
        self.frames.last()
    }
}
