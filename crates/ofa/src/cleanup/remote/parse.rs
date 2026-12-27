//! Reads what the scan script printed. Everything the host sends is
//! untrusted: this is a bounded `Write` sink that takes a record only when
//! it is whole, in the order the script prints them, with every field
//! checked, and stops at the first thing it does not expect. Nothing is
//! guessed or converted: a rejected record fails the whole scan.
use super::{
    Item,
    docker::{self, DockerPin, DockerSkipped},
    table::Row,
};
use crate::cleanup::home::FileId;
use std::io;

/// The longest field: a Linux path.
pub(super) const MAX_FIELD: usize = 4096;
/// The longest system name taken from `uname -s`.
const MAX_UNAME: usize = 64;

/// Why the host refused a row it found, in the script's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    // keep-sorted start
    /// A check could not run or a command failed.
    Failed,
    /// It is the home folder, or holds it.
    Home,
    /// It lacks what shows it is the tool's own cache.
    Marker,
    /// It is a mount point or holds one.
    Mount,
    /// Its name holds a space, a backslash or a control character, which
    /// the mount table cannot be compared against safely.
    Name,
    /// A pane's folder is in it.
    Open,
    /// Someone else owns it.
    Owner,
    /// It, or a folder on the way to it, is a link, or it is no folder.
    Symlink,
    // keep-sorted end
}

impl Why {
    fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "failed" => Self::Failed,
            "home" => Self::Home,
            "marker" => Self::Marker,
            "mount" => Self::Mount,
            "name" => Self::Name,
            "open" => Self::Open,
            "owner" => Self::Owner,
            "symlink" => Self::Symlink,
            _ => return None,
        })
    }
}

/// The id an SSH device names itself by: `machine:boot` from its machine
/// id and this boot's id, or the one of them it has. Each is 32 lowercase
/// hex digits or a 36-character UUID. A removal carries the scan's, and the
/// device refuses it unless the id is its own now: another device, a clone
/// sharing the machine id, or a reboot since the scan removes nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeviceId(String);

impl DeviceId {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let valid = match text.split_once(':') {
            Some((machine, boot)) => part(machine) && part(boot),
            None => part(text),
        };
        valid.then(|| Self(text.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// One id: 32 lowercase hex digits, or 36 of them and dashes.
fn part(text: &str) -> bool {
    let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    match text.len() {
        32 => text.chars().all(hex),
        36 => text.chars().all(|c| hex(c) || c == '-'),
        _ => false,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("the SSH device sent an id of its own that is neither 32 hex digits nor a UUID")]
    BadDeviceId,
    #[error("the SSH device named a Docker endpoint or daemon that cannot be its own")]
    BadDockerPin,
    #[error("the SSH device sent a flag that is neither 0 nor 1")]
    BadFlag,
    #[error("the SSH device sent an image id that is not sha256 and 64 hex digits")]
    BadImageId,
    #[error("the SSH device sent a number that is not plain decimal")]
    BadNumber,
    #[error("the SSH device sent a name with a control or formatting character")]
    ControlByte,
    #[error("the SSH device sent the same image twice")]
    DuplicateImage,
    #[error("the SSH device sent a field longer than a path may be")]
    FieldTooLong,
    #[error("the SSH device's answer ended in the middle")]
    Incomplete,
    #[error("the SSH device did not say its system")]
    MissingUname,
    #[error("the SSH device sent a name that is not UTF-8")]
    NotUtf8,
    #[error("the SSH device sent a path that is not absolute")]
    RelativePath,
    #[error("the SSH device's answer is larger than allowed")]
    TooLarge,
    #[error("the SSH device sent more images than a scan offers")]
    TooManyImages,
    #[error("the SSH device sent a '{0}' record out of order")]
    Unexpected(char),
    #[error("the SSH device gave a reason this version does not know")]
    UnknownReason,
    #[error("the SSH device named a row the scan did not ask about")]
    UnknownRow,
    #[error("the SSH device sent a record this version does not know")]
    UnknownTag,
    #[error("the SSH device gave a warning this version does not know")]
    UnknownWarning,
    #[error("the SSH device sent a path that is not its row's folder")]
    WrongPath,
    // keep-sorted end
}

/// What one scan found.
#[derive(Debug, Default)]
pub(super) struct Parsed {
    /// The id the device names itself by, when it has one.
    pub(super) device_id: Option<DeviceId>,
    /// The daemon its Docker items were found on.
    pub(super) docker: Option<DockerPin>,
    /// Why it has no Docker part, when `docker` is there but unusable.
    pub(super) docker_skipped: Option<DockerSkipped>,
    pub(super) free_kib: Option<u64>,
    pub(super) items: Vec<Item>,
    /// `ps` failed or listed nothing (BusyBox has no `-e`), so every row
    /// counts as busy and none is safe to delete automatically.
    pub(super) ps_unsupported: bool,
    pub(super) refused: Vec<(&'static str, Why)>,
    pub(super) uname: String,
}

pub(super) struct Parser<'a> {
    docker: docker::Records,
    error: Option<Error>,
    field: Vec<u8>,
    free_seen: bool,
    last_row: Option<usize>,
    limit: usize,
    open_row: Option<usize>,
    parsed: Parsed,
    record: Vec<String>,
    rows: &'a [Row],
    seen: usize,
    uname_seen: bool,
}

impl<'a> Parser<'a> {
    /// A parser for a scan of `rows` that takes at most `limit` bytes.
    pub(super) fn new(rows: &'a [Row], limit: usize) -> Self {
        Self {
            docker: docker::Records::default(),
            error: None,
            field: Vec::new(),
            free_seen: false,
            last_row: None,
            limit,
            open_row: None,
            parsed: Parsed::default(),
            record: Vec::new(),
            rows,
            seen: 0,
            uname_seen: false,
        }
    }

    /// What the scan found, or why its answer was refused.
    pub(super) fn finish(self) -> Result<Parsed, Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        if !self.field.is_empty() || !self.record.is_empty() || self.open_row.is_some() {
            return Err(if self.uname_seen {
                Error::Incomplete
            } else {
                Error::MissingUname
            });
        }
        if !self.uname_seen {
            return Err(Error::MissingUname);
        }
        let mut parsed = self.parsed;
        parsed.docker = self.docker.pin;
        parsed.docker_skipped = self.docker.skipped;
        Ok(parsed)
    }

    /// The error that stopped it, if one did.
    pub(super) fn failed(&self) -> bool {
        self.error.is_some()
    }

    fn end_field(&mut self) -> Result<(), Error> {
        let text = field_text(std::mem::take(&mut self.field))?;
        self.record.push(text);
        let wanted = match self.record[0].as_str() {
            "H" => 1,
            "B" | "F" | "N" | "S" | "U" | "W" => 2,
            "E" | "I" | "P" => 3,
            "R" => 7,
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
        if !self.uname_seen && tag != 'U' {
            return Err(Error::Unexpected(tag));
        }
        match tag {
            'U' => {
                if self.uname_seen {
                    return Err(Error::Unexpected(tag));
                }
                if record[1].len() > MAX_UNAME {
                    return Err(Error::FieldTooLong);
                }
                self.uname_seen = true;
                self.parsed.uname = record[1].clone();
            }
            'N' => {
                // Right after the system, once.
                if self.parsed.device_id.is_some() || self.free_seen {
                    return Err(Error::Unexpected(tag));
                }
                let id = DeviceId::parse(&record[1]).ok_or(Error::BadDeviceId)?;
                self.parsed.device_id = Some(id);
            }
            'F' => {
                if self.free_seen {
                    return Err(Error::Unexpected(tag));
                }
                self.free_seen = true;
                self.parsed.free_kib = Some(number(&record[1])?);
            }
            'W' if record[1] == "ps" => {
                if self.parsed.ps_unsupported || self.last_row.is_some() || self.docker.started() {
                    return Err(Error::Unexpected(tag));
                }
                self.parsed.ps_unsupported = true;
            }
            'W' => {
                let skipped = DockerSkipped::parse(&record[1]).ok_or(Error::UnknownWarning)?;
                if self.open_row.is_some() {
                    return Err(Error::Unexpected(tag));
                }
                self.docker.skip(skipped)?;
            }
            'P' => {
                if self.open_row.is_some() {
                    return Err(Error::Unexpected(tag));
                }
                self.docker.pin(&record[1], &record[2])?;
            }
            'I' => {
                let bytes = number(&record[2])?;
                let item = self.docker.image(&record[1], bytes)?;
                self.parsed.items.push(item);
            }
            'B' => {
                if let Some(item) = self.docker.build_cache(&record[1])? {
                    self.parsed.items.push(item);
                }
            }
            'S' => {
                let row = self.row_number(&record[1])?;
                if self.open_row.is_some()
                    || self.docker.started()
                    || self.last_row.is_some_and(|last| last >= row)
                {
                    return Err(Error::Unexpected(tag));
                }
                self.open_row = Some(row);
                self.last_row = Some(row);
            }
            'R' | 'E' => {
                let index = self.row_number(&record[1])?;
                if self.open_row != Some(index) || self.docker.started() {
                    return Err(Error::Unexpected(tag));
                }
                let row = self.rows[index];
                if tag == 'E' {
                    let why = Why::parse(&record[2]).ok_or(Error::UnknownReason)?;
                    self.parsed.refused.push((row.name, why));
                } else {
                    self.parsed.items.push(found(&row, &record[2..])?);
                }
                self.open_row = None;
            }
            _ => return Err(Error::UnknownTag),
        }
        Ok(())
    }

    fn row_number(&self, field: &str) -> Result<usize, Error> {
        usize::try_from(number(field)?)
            .ok()
            .filter(|row| *row < self.rows.len())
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
            } else if self.field.len() >= MAX_FIELD {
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

/// A Unicode format character (general category Cf: bidirectional
/// controls, zero-width marks and the like), or a line or paragraph
/// separator. Each can make a path shown in the drawer read as another.
/// One field the device sent: UTF-8 with no control or format character.
pub(super) fn field_text(bytes: Vec<u8>) -> Result<String, Error> {
    let text = String::from_utf8(bytes).map_err(|_| Error::NotUtf8)?;
    if text.chars().any(|c| c.is_control() || invisible(c)) {
        return Err(Error::ControlByte);
    }
    Ok(text)
}

fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{890}'..='\u{891}'
            | '\u{8e2}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0001}'
            | '\u{e0020}'..='\u{e007f}'
    )
}

/// A plain decimal number: digits only, no sign, within `u64`.
pub(super) fn number(field: &str) -> Result<u64, Error> {
    if field.is_empty() || !field.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::BadNumber);
    }
    field.parse().map_err(|_| Error::BadNumber)
}

/// A row's `R` fields after its number: its resolved path, device, inode,
/// size in KiB and whether a program of it runs.
fn found(row: &Row, fields: &[String]) -> Result<Item, Error> {
    let [path, dev, ino, kib, busy] = fields else {
        return Err(Error::Incomplete);
    };
    check_path(path, row)?;
    let busy = match busy.as_str() {
        "0" => false,
        "1" => true,
        _ => return Err(Error::BadFlag),
    };
    Ok(Item::DevCache {
        busy,
        file: FileId {
            dev: number(dev)?,
            ino: number(ino)?,
        },
        kib: number(kib)?,
        path: path.clone(),
        row: row.name,
    })
}

/// An absolute path of plain components, at least two, ending in the
/// row's own folder.
fn check_path(path: &str, row: &Row) -> Result<(), Error> {
    let Some(rest) = path.strip_prefix('/') else {
        return Err(Error::RelativePath);
    };
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() < 2 || parts.iter().any(|part| matches!(*part, "" | "." | "..")) {
        return Err(Error::WrongPath);
    }
    if row.suffix.is_empty() {
        return Ok(());
    }
    let suffix: Vec<&str> = row.suffix.split('/').collect();
    if parts.len() <= suffix.len() || !parts.ends_with(&suffix) {
        return Err(Error::WrongPath);
    }
    Ok(())
}
