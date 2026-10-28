//! The language server protocol's framing: each JSON message follows a
//! `Content-Length` header and a blank line. Reading is bounded, so a
//! server cannot make the client hold an unbounded message.
use super::Error;
use std::io::{BufRead, Write};

/// The largest message read; a bigger one ends the connection.
pub(crate) const MAX_MESSAGE: usize = 32 * 1024 * 1024;
/// The longest header line read.
const MAX_HEADER: usize = 1024;

/// Writes `message` with its header and flushes it.
pub(crate) fn write(writer: &mut impl Write, message: &serde_json::Value) -> Result<(), Error> {
    let body = serde_json::to_vec(message).map_err(Error::Json)?;
    write!(writer, "Content-Length: {}\r\n\r\n", body.len()).map_err(Error::Io)?;
    writer.write_all(&body).map_err(Error::Io)?;
    writer.flush().map_err(Error::Io)
}

/// Reads one message, or `None` once the server closed its output between
/// messages.
pub(crate) fn read(reader: &mut impl BufRead) -> Result<Option<serde_json::Value>, Error> {
    let mut length = None;
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = std::io::Read::take(&mut *reader, MAX_HEADER as u64)
            .read_until(b'\n', &mut line)
            .map_err(Error::Io)?;
        if read == 0 {
            return match length {
                None => Ok(None),
                Some(_) => Err(Error::Stopped),
            };
        }
        if !line.ends_with(b"\n") {
            return Err(Error::Header);
        }
        let text = std::str::from_utf8(&line)
            .map_err(|_| Error::Header)?
            .trim();
        if text.is_empty() {
            break;
        }
        if let Some((name, value)) = text.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = Some(value.trim().parse::<usize>().map_err(|_| Error::Header)?);
        }
    }
    let length = length.ok_or(Error::Header)?;
    if length > MAX_MESSAGE {
        return Err(Error::TooLarge { limit: MAX_MESSAGE });
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).map_err(Error::Io)?;
    serde_json::from_slice(&body).map(Some).map_err(Error::Json)
}

#[cfg(test)]
mod tests;
