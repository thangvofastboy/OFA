use super::*;
use crate::frame::{FRAME_CEILING, ImageWriter};
use std::collections::VecDeque;

/// Each read yields the next byte, or `WouldBlock` for `None`.
struct Trickle(VecDeque<Option<u8>>);

impl Read for Trickle {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.0.pop_front() {
            Some(Some(byte)) => {
                buf[0] = byte;
                Ok(1)
            }
            Some(None) => Err(io::ErrorKind::WouldBlock.into()),
            None => Ok(0),
        }
    }
}

/// Each write accepts one byte when the script says so, else `WouldBlock`.
struct Accepts(VecDeque<bool>);

impl Write for Accepts {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        match self.0.pop_front() {
            Some(true) => Ok(1),
            _ => Err(io::ErrorKind::WouldBlock.into()),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_partial_frame_times_out_only_after_it_stops_progressing() {
    let expected = ServerMessage::TerminalBell { count: 300 };
    let frame = encode_message(&expected, MAX_FRAME_SIZE).unwrap();
    let mut input = Trickle(frame.iter().copied().map(Some).collect());
    let mut reader = FrameReader::new();
    let step = TIMEOUT - POLL;
    let start = Instant::now();
    // Each byte arrives just inside the idle timeout, so the frame as a whole
    // takes far longer than `TIMEOUT` and is still accepted.
    let mut message = None;
    for (index, _) in frame.iter().enumerate() {
        let now = start + step * u32::try_from(index).unwrap();
        message = reader.poll_at(&mut input, now).unwrap();
    }
    assert_eq!(message, Some(expected));
    assert!(reader.progressed.is_none());
}

#[test]
fn a_stalled_partial_frame_times_out_and_keeps_its_bytes() {
    let frame =
        encode_message(&ServerMessage::TerminalBell { count: 300 }, MAX_FRAME_SIZE).unwrap();
    let mut input = Trickle([Some(frame[0]), Some(frame[1]), None, None].into());
    let mut reader = FrameReader::new();
    let start = Instant::now();
    assert!(reader.poll_at(&mut input, start).unwrap().is_none());
    let last = start + TIMEOUT;
    assert!(reader.poll_at(&mut input, last).unwrap().is_none());
    // A read timeout within the idle window keeps the partial prefix.
    assert!(
        reader
            .poll_at(&mut input, last + TIMEOUT)
            .unwrap()
            .is_none()
    );
    assert_eq!(reader.bytes, frame[..2]);
    assert!(matches!(
        reader.poll_at(&mut input, last + TIMEOUT + POLL),
        Err(Error::PartialFrameTimeout)
    ));
    assert_eq!(reader.bytes, frame[..2]);
}

#[test]
fn an_image_write_times_out_only_after_it_stops_progressing() {
    let bytes = [7; 4];
    let mut stream = Accepts([true, false, true, true, true].into());
    let mut writer = ImageWriter::default();
    let step = COMMAND_TIMEOUT - POLL;
    let start = Instant::now();
    assert!(!writer.poll_at(&mut stream, &bytes, start).unwrap());
    // A blocked write inside the idle window neither fails nor counts as progress.
    assert!(!writer.poll_at(&mut stream, &bytes, start + step).unwrap());
    assert!(!writer.poll_at(&mut stream, &bytes, start + step).unwrap());
    assert!(
        !writer
            .poll_at(&mut stream, &bytes, start + step * 2)
            .unwrap()
    );
    assert!(
        writer
            .poll_at(&mut stream, &bytes, start + step * 3)
            .unwrap()
    );
    assert_eq!(writer.offset, bytes.len());

    let mut stalled = Accepts([true].into());
    let mut writer = ImageWriter::default();
    assert!(!writer.poll_at(&mut stalled, &bytes, start).unwrap());
    assert!(!writer.poll_at(&mut stalled, &bytes, start + step).unwrap());
    assert!(matches!(
        writer.check_timeout_at(start + COMMAND_TIMEOUT),
        Err(Error::ClipboardImageWriteTimeout)
    ));
}

#[test]
fn an_image_write_that_never_progresses_times_out_from_its_first_attempt() {
    let mut stream = Accepts(VecDeque::new());
    let mut writer = ImageWriter::default();
    let start = Instant::now();
    assert!(!writer.poll_at(&mut stream, &[7; 4], start).unwrap());
    assert!(matches!(
        writer.poll_at(&mut stream, &[7; 4], start + COMMAND_TIMEOUT),
        Err(Error::ClipboardImageWriteTimeout)
    ));
    assert_eq!(writer.offset, 0);
}

#[test]
fn a_trickling_frame_ends_at_the_ceiling() {
    let mut reader = FrameReader::new();
    let start = Instant::now();
    // A length prefix for a frame far longer than the bytes that follow, then
    // one byte every half `TIMEOUT`: never idle, yet the link ends at the
    // ceiling.
    let mut input = Trickle(VecDeque::from([Some(0), Some(16), Some(0), Some(0)]));
    let mut now = start;
    while now.saturating_duration_since(start) <= FRAME_CEILING {
        assert!(reader.poll_at(&mut input, now).unwrap().is_none());
        now += TIMEOUT / 2;
        input.0.push_back(Some(1));
    }
    assert!(matches!(
        reader.poll_at(&mut input, now),
        Err(Error::PartialFrameTimeout)
    ));
}
