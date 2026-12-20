//! Incremental frame reads that survive socket timeouts. Restarting a partial
//! read would silently corrupt framing, so the prefix and payload are retained.

use crate::{
    Error, Result,
    limits::{COMMAND_TIMEOUT, POLL, TIMEOUT},
    protocol::*,
};
use std::{
    io::{self, Read, Write},
    time::Instant,
};

/// Only one bounded write attempt per poll; never restart a partial frame.
#[derive(Default)]
pub(crate) struct ImageWriter {
    pub(crate) offset: usize,
    /// The first write attempt, then the last write that made progress. The
    /// deadline is an idle timeout: a slow link that keeps draining the image
    /// is never cut, one that stops accepting bytes is.
    pub(crate) progressed: Option<Instant>,
}

impl ImageWriter {
    pub(crate) fn check_timeout(&self) -> Result<()> {
        self.check_timeout_at(Instant::now())
    }

    pub(crate) fn check_timeout_at(&self, now: Instant) -> Result<()> {
        if self
            .progressed
            .is_some_and(|progressed| now.saturating_duration_since(progressed) >= COMMAND_TIMEOUT)
        {
            return Err(Error::ClipboardImageWriteTimeout);
        }
        Ok(())
    }

    pub(crate) fn poll(&mut self, stream: &mut impl Write, bytes: &[u8]) -> Result<bool> {
        self.poll_at(stream, bytes, Instant::now())
    }

    pub(crate) fn poll_at(
        &mut self,
        stream: &mut impl Write,
        bytes: &[u8],
        now: Instant,
    ) -> Result<bool> {
        self.check_timeout_at(now)?;
        // A write that never succeeds still times out from its first attempt.
        self.progressed.get_or_insert(now);
        let end = bytes.len().min(self.offset + 64 * 1024);
        match stream.write(&bytes[self.offset..end]) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::WriteZero).into()),
            Ok(n) => {
                self.offset += n;
                self.progressed = Some(now);
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(error.into()),
        }
        Ok(self.offset == bytes.len())
    }
}

/// Keep partially read prefixes/payloads across socket timeouts. Restarting
/// read_exact after a timeout would silently corrupt framing.
pub(crate) struct FrameReader {
    pub(crate) bytes: Vec<u8>,
    pub(crate) target: usize,
    /// When the partial frame last received bytes; `None` between frames.
    /// The deadline is an idle timeout, so a large frame on a slow link that
    /// keeps arriving is never cut.
    pub(crate) progressed: Option<Instant>,
    /// When the partial frame's first byte arrived. However steadily bytes
    /// trickle in, a frame older than `FRAME_CEILING` ends the link, so one
    /// byte every few seconds cannot hold the frame (and the commands queued
    /// behind it) forever.
    pub(crate) first_byte: Option<Instant>,
}

/// The longest one frame may take to arrive in full: a 32 MiB frame at about
/// 0.5 Mbit/s.
pub(crate) const FRAME_CEILING: std::time::Duration = std::time::Duration::from_secs(600);

impl FrameReader {
    pub(crate) fn new() -> Self {
        Self {
            bytes: Vec::new(),
            target: 4,
            progressed: None,
            first_byte: None,
        }
    }

    /// Drain a progressing frame before retrying a backpressured write. Stop at
    /// one complete frame, 1 MiB, or one poll interval, whichever comes first.
    /// An idle/interrupting read yields immediately, not 128 receive timeouts.
    pub(crate) fn poll_batch(
        &mut self,
        stream: &mut (impl Read + ?Sized),
    ) -> Result<Option<ServerMessage>> {
        let started = Instant::now();
        for _ in 0..128 {
            let previous = self.bytes.len();
            if let Some(message) = self.poll(stream)? {
                return Ok(Some(message));
            }
            if self.bytes.len() == previous || started.elapsed() >= POLL {
                break;
            }
        }
        Ok(None)
    }

    pub(crate) fn poll(
        &mut self,
        stream: &mut (impl Read + ?Sized),
    ) -> Result<Option<ServerMessage>> {
        self.poll_at(stream, Instant::now())
    }

    pub(crate) fn poll_at(
        &mut self,
        stream: &mut (impl Read + ?Sized),
        now: Instant,
    ) -> Result<Option<ServerMessage>> {
        if self
            .progressed
            .is_some_and(|t| now.saturating_duration_since(t) > TIMEOUT)
            || self
                .first_byte
                .is_some_and(|t| now.saturating_duration_since(t) > FRAME_CEILING)
        {
            tracing::warn!(category = "partial_frame", "client timeout");
            return Err(Error::PartialFrameTimeout);
        }
        let mut buf = [0; 8192];
        let len = buf.len().min(self.target - self.bytes.len());
        match stream.read(&mut buf[..len]) {
            Ok(0) => {
                return Err(Error::SocketClosed);
            }
            Ok(n) => {
                self.progressed = Some(now);
                self.first_byte.get_or_insert(now);
                self.bytes.extend_from_slice(&buf[..n]);
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                return Ok(None);
            }
            Err(e) => return Err(e.into()),
        }
        if self.bytes.len() != self.target {
            return Ok(None);
        }
        if self.target == 4 {
            let prefix = self
                .bytes
                .as_slice()
                .try_into()
                .map_err(|_| Error::FramePrefix)?;
            let len = u32::from_le_bytes(prefix) as usize;
            if len == 0 || len > MAX_GRAPHICS_FRAME_SIZE {
                return Err(Error::FrameLength);
            }
            self.target += len;
            return Ok(None);
        }
        let message = decode_payload(&self.bytes[4..])?;
        self.bytes.clear();
        // One graphics frame must not pin up to 32 MiB for the connection's life.
        if self.bytes.capacity() > MAX_FRAME_SIZE {
            self.bytes = Vec::new();
        }
        self.target = 4;
        self.progressed = None;
        self.first_byte = None;
        Ok(Some(message))
    }
}
