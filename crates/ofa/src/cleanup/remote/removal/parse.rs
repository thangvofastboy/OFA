//! Reads what the removal script printed, as untrusted as the scan's
//! answer, but unlike the scan a bad record never discards what came
//! before it: an item the device said it removed stays removed, the one
//! whose `rm` it had started (`X`) becomes "may be partly removed", and the
//! rest "not started", which the batch turns into unconfirmed.
use super::super::parse::{Error, field_text, number};
use super::Removed;
use std::io;

/// Why the device refused the whole batch before it removed anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// It is not the device the scan ran on, or has no id to say so.
    Device,
    /// It read a request line it did not expect.
    Input,
    /// It would have run as root.
    Root,
    /// `rm`, `stat`, `ps`, `id` or `df` is not in `/usr/bin` or `/bin`.
    Tools,
}

/// A bounded `Write` sink for one batch whose items were sent under the
/// numbers in `sent`, in order.
pub(super) struct Parser<'a> {
    /// The open item's `rm` has started.
    cut: bool,
    error: Option<Error>,
    field: Vec<u8>,
    free_kib: Option<u64>,
    limit: usize,
    /// The position in `sent` of the item started and not yet answered.
    open: Option<usize>,
    /// The position in `sent` the next `S` must name.
    next: usize,
    record: Vec<String>,
    refusal: Option<Refusal>,
    results: Vec<Option<Removed>>,
    seen: usize,
    sent: &'a [usize],
    uname: Option<String>,
}

/// What one batch came to.
#[derive(Debug)]
pub(super) struct Answer {
    pub(super) error: Option<Error>,
    pub(super) free_kib: Option<u64>,
    pub(super) refusal: Option<Refusal>,
    /// One per sent item: what the device said, `Partly` for the one whose
    /// `rm` it had started, `NotStarted` for the rest.
    pub(super) results: Vec<Removed>,
    pub(super) uname: Option<String>,
}

impl<'a> Parser<'a> {
    pub(super) fn new(sent: &'a [usize], limit: usize) -> Self {
        Self {
            cut: false,
            error: None,
            field: Vec::new(),
            free_kib: None,
            limit,
            open: None,
            next: 0,
            record: Vec::new(),
            refusal: None,
            results: vec![None; sent.len()],
            seen: 0,
            sent,
            uname: None,
        }
    }

    pub(super) fn failed(&self) -> bool {
        self.error.is_some()
    }

    pub(super) fn finish(self) -> Answer {
        let mut error = self.error;
        if error.is_none() && (!self.field.is_empty() || !self.record.is_empty()) {
            error = Some(Error::Incomplete);
        }
        if error.is_none() && self.uname.is_none() {
            error = Some(Error::MissingUname);
        }
        // A Linux device that refused nothing answers every item it was
        // sent; ending before that is a failure, not a quiet success.
        if error.is_none()
            && self.refusal.is_none()
            && self.uname.as_deref() == Some("Linux")
            && self.results.iter().any(Option::is_none)
        {
            error = Some(Error::Incomplete);
        }
        let open = self.open.filter(|_| self.cut);
        let results = self
            .results
            .into_iter()
            .enumerate()
            .map(|(position, result)| {
                result.unwrap_or(if open == Some(position) {
                    Removed::Partly
                } else {
                    Removed::NotStarted
                })
            })
            .collect();
        Answer {
            error,
            free_kib: self.free_kib,
            refusal: self.refusal,
            results,
            uname: self.uname,
        }
    }

    fn end_field(&mut self) -> Result<(), Error> {
        let text = field_text(std::mem::take(&mut self.field))?;
        self.record.push(text);
        let wanted = match self.record[0].as_str() {
            "H" => 1,
            "F" | "S" | "U" | "W" | "X" => 2,
            "E" => 4,
            _ => return Err(Error::UnknownTag),
        };
        if self.record.len() == wanted {
            let record = std::mem::take(&mut self.record);
            self.take(&record)?;
        }
        Ok(())
    }

    fn take(&mut self, record: &[String]) -> Result<(), Error> {
        let tag = record[0].chars().next().unwrap_or('?');
        if tag == 'H' {
            return Ok(());
        }
        if self.uname.is_none() && tag != 'U' {
            return Err(Error::Unexpected(tag));
        }
        // Nothing may follow a refusal or the free space.
        if self.refusal.is_some() || self.free_kib.is_some() {
            return Err(Error::Unexpected(tag));
        }
        match tag {
            'U' => {
                if self.uname.is_some() || record[1].len() > 64 {
                    return Err(Error::Unexpected(tag));
                }
                self.uname = Some(record[1].clone());
            }
            'W' => {
                if self.next > 0 || self.open.is_some() {
                    return Err(Error::Unexpected(tag));
                }
                self.refusal = Some(match record[1].as_str() {
                    "device" => Refusal::Device,
                    "input" => Refusal::Input,
                    "root" => Refusal::Root,
                    "tools" => Refusal::Tools,
                    _ => return Err(Error::UnknownWarning),
                });
            }
            'S' => {
                if self.open.is_some() {
                    return Err(Error::Unexpected(tag));
                }
                let position = self.position(&record[1])?;
                // The script answers every item it was sent, in order.
                if position != self.next {
                    return Err(Error::Unexpected(tag));
                }
                self.open = Some(position);
                self.next = position + 1;
                self.cut = false;
            }
            'X' => {
                let position = self.position(&record[1])?;
                if self.open != Some(position) || self.cut {
                    return Err(Error::Unexpected(tag));
                }
                self.cut = true;
            }
            'E' => {
                let position = self.position(&record[1])?;
                if self.open != Some(position) {
                    return Err(Error::Unexpected(tag));
                }
                let kib = number(&record[3])?;
                let removed = Removed::parse(&record[2], kib).ok_or(Error::UnknownReason)?;
                self.results[position] = Some(removed);
                self.open = None;
            }
            'F' => {
                if self.open.is_some() {
                    return Err(Error::Unexpected(tag));
                }
                self.free_kib = Some(number(&record[1])?);
            }
            _ => return Err(Error::UnknownTag),
        }
        Ok(())
    }

    /// The position in `sent` of item number `field`.
    fn position(&self, field: &str) -> Result<usize, Error> {
        let n = usize::try_from(number(field)?).map_err(|_| Error::UnknownRow)?;
        self.sent
            .iter()
            .position(|sent| *sent == n)
            .ok_or(Error::UnknownRow)
    }

    fn fail(&mut self, error: Error) -> io::Error {
        self.error = Some(error);
        io::Error::new(
            io::ErrorKind::InvalidData,
            "refused the SSH device's answer",
        )
    }
}

impl io::Write for Parser<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.error.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "already refused",
            ));
        }
        for &byte in buf {
            self.seen += 1;
            if self.seen > self.limit {
                return Err(self.fail(Error::TooLarge));
            }
            if byte == 0 {
                if let Err(error) = self.end_field() {
                    return Err(self.fail(error));
                }
            } else if self.field.len() >= super::super::parse::MAX_FIELD {
                return Err(self.fail(Error::FieldTooLong));
            } else {
                self.field.push(byte);
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
