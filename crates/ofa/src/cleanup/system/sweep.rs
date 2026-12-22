//! Read-only previews of the administrator's sweeps: rotated system logs,
//! crash reports, core dumps, and snapd's download cache. A preview runs no
//! program: it only lists directories and reads entries' metadata, never
//! following a link, and offers exactly what the `find` expression of
//! [`sweep_find_args`] deletes when the helper runs it as root.

use super::{CacheSize, Entry, MAX_FILES, Part, under};
use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

/// Each sweep's fixed directory; the helper's are the same.
pub(in crate::cleanup) const ROTATED_LOGS: &str = "/var/log";
pub(in crate::cleanup) const CRASH_REPORTS: &str = "/var/crash";
pub(in crate::cleanup) const COREDUMPS: &str = "/var/lib/systemd/coredump";
pub(in crate::cleanup) const SNAPD_CACHE: &str = "/var/lib/snapd/cache";

/// A rotated log is offered once it has not been written for this long
/// (`find -mmin +60`).
const ROTATED_AGE: Duration = Duration::from_secs(60 * 60);
/// `-maxdepth 3` below `/var/log`.
const ROTATED_DEPTH: usize = 3;
/// The journal's directory below `/var/log`; the journal part owns it.
const JOURNAL: &str = "journal";

/// The regular expressions `find -regex` matches rotated logs with, against
/// the whole path. [`rotated_name`] is the same test on a file name.
// The character before `.N` is not a digit or a dot, so a live per-client
// log such as samba's `log.192.168.1.5` is not taken for a rotated one.
const ROTATED_NUMBERED: &str = r".*[^0-9.]\.([0-9]{1,3}(\.(gz|xz|zst|bz2))?|old)";
const ROTATED_DATED: &str = r".*-[0-9]{8}(\.gz)?";

/// The fixed directory `part` sweeps; `None` for the parts that are not
/// sweeps.
pub(in crate::cleanup) fn sweep_dir(part: Part) -> Option<&'static str> {
    match part {
        Part::RotatedLogs => Some(ROTATED_LOGS),
        Part::CrashReports => Some(CRASH_REPORTS),
        Part::Coredumps => Some(COREDUMPS),
        Part::SnapdCache => Some(SNAPD_CACHE),
        Part::AptCache | Part::Packages | Part::Snaps | Part::Journal => None,
    }
}

/// The `find` arguments that delete what `part` offers below `dir`, ending
/// in `-delete`, its only action. Without `-L`, `find` follows no link, and
/// `-type f` never matches a directory. Every path is built from `dir`, so a
/// test on a temporary directory runs the expression the helper runs.
pub(in crate::cleanup) fn sweep_find_args(part: Part, dir: &str) -> Option<Vec<String>> {
    let depth_one = ["-xdev", "-mindepth", "1", "-maxdepth", "1", "-type", "f"];
    let mut args = vec![dir.to_owned()];
    match part {
        Part::RotatedLogs => {
            // `-delete` turns on `-depth`, under which `-prune` does nothing,
            // so the journal is left out by its paths.
            let journal = format!("{dir}/{JOURNAL}");
            let journal_files = format!("{journal}/*");
            let depth = ROTATED_DEPTH.to_string();
            args.extend(
                [
                    "-xdev",
                    "-maxdepth",
                    &depth,
                    "!",
                    "-path",
                    &journal,
                    "!",
                    "-path",
                    &journal_files,
                    "-type",
                    "f",
                    "-mmin",
                    "+60",
                    "-regextype",
                    "posix-extended",
                    "(",
                    "-regex",
                    ROTATED_NUMBERED,
                    "-o",
                    "-regex",
                    ROTATED_DATED,
                    ")",
                ]
                .map(str::to_owned),
            );
        }
        Part::CrashReports => {
            args.extend(depth_one.map(str::to_owned));
            args.extend(
                [
                    "(",
                    "-name",
                    "*.crash",
                    "-o",
                    "-name",
                    "*.upload",
                    "-o",
                    "-name",
                    "*.uploaded",
                    ")",
                ]
                .map(str::to_owned),
            );
        }
        Part::Coredumps => {
            args.extend(depth_one.map(str::to_owned));
            args.extend(["-name", "core.*"].map(str::to_owned));
        }
        Part::SnapdCache => args.extend(depth_one.map(str::to_owned)),
        Part::AptCache | Part::Packages | Part::Snaps | Part::Journal => return None,
    }
    args.push("-delete".to_owned());
    Some(args)
}

/// Whether `name` is a rotated log's, as [`ROTATED_NUMBERED`] and
/// [`ROTATED_DATED`] match it: `NAME.N` with N of 1 to 3 digits, optionally
/// compressed, `NAME.old`, or `NAME-YYYYMMDD`, optionally gzipped. Bounding N
/// keeps numbered data files such as MySQL binlogs out. NAME may be empty,
/// as the expressions allow.
pub(in crate::cleanup) fn rotated_name(name: &[u8]) -> bool {
    let numbered = |name: &[u8]| {
        name.iter()
            .rposition(|byte| *byte == b'.')
            .is_some_and(|dot| {
                let digits = &name[dot + 1..];
                (1..=3).contains(&digits.len())
                    && digits.iter().all(u8::is_ascii_digit)
                    // An empty NAME follows the path's `/`, which the expression allows.
                    && dot.checked_sub(1).is_none_or(|before| {
                        !name[before].is_ascii_digit() && name[before] != b'.'
                    })
            })
    };
    let dated = |name: &[u8]| {
        name.len() >= 9
            && name[name.len() - 9] == b'-'
            && name[name.len() - 8..].iter().all(u8::is_ascii_digit)
    };
    let uncompressed = [&b".gz"[..], b".xz", b".zst", b".bz2"]
        .iter()
        .find_map(|suffix| name.strip_suffix(*suffix));
    numbered(name)
        || uncompressed.is_some_and(numbered)
        || name.strip_suffix(b".old").is_some_and(|stem| {
            stem.last()
                .is_none_or(|before| !before.is_ascii_digit() && *before != b'.')
        })
        || dated(name)
        || name.strip_suffix(b".gz").is_some_and(dated)
}

/// Whether `dir` is a directory, not a link, owned by `owner`: the checks
/// the helper makes before it sweeps.
pub(in crate::cleanup) fn owned_dir(dir: &Path, owner: u32) -> bool {
    fs::symlink_metadata(dir).is_ok_and(|metadata| {
        metadata.is_dir() && identity(&metadata).is_some_and(|(uid, _)| uid == owner)
    })
}

/// A file's owner and device.
#[cfg(unix)]
fn identity(metadata: &fs::Metadata) -> Option<(u32, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((metadata.uid(), metadata.dev()))
}

/// Neither is known here, so no directory is ever taken as root's.
#[cfg(not(unix))]
fn identity(_: &fs::Metadata) -> Option<(u32, u64)> {
    None
}

/// What sweeping `part` on the machine at `root` deletes, as one entry, when
/// its directory passes [`owned_dir`] for `owner` and holds something to
/// delete. A rotated log counts when its mtime is more than an hour before
/// `now`. Only root can list snapd's cache, so its size is unknown.
pub(in crate::cleanup) fn preview(
    root: &Path,
    part: Part,
    owner: u32,
    now: SystemTime,
) -> Option<Entry> {
    let dir = under(root, sweep_dir(part)?);
    if !owned_dir(&dir, owner) {
        return None;
    }
    let (_, device) = identity(&fs::symlink_metadata(&dir).ok()?)?;
    let mut tally = Tally {
        bytes: 0,
        complete: true,
        files: 0,
        read: 0,
    };
    match part {
        Part::RotatedLogs => {
            let old = |metadata: &fs::Metadata| {
                metadata
                    .modified()
                    .ok()
                    .and_then(|mtime| now.duration_since(mtime).ok())
                    .is_some_and(|age| age > ROTATED_AGE)
            };
            tally.walk(&dir, 1, ROTATED_DEPTH, device, &|name, depth, metadata| {
                !(depth == 1 && name == JOURNAL.as_bytes()) && rotated_name(name) && old(metadata)
            });
        }
        Part::CrashReports => tally.walk(&dir, 1, 1, device, &|name, _, _| {
            [&b".crash"[..], b".upload", b".uploaded"]
                .iter()
                .any(|suffix| name.ends_with(suffix))
        }),
        Part::Coredumps => {
            tally.walk(&dir, 1, 1, device, &|name, _, _| name.starts_with(b"core."));
        }
        Part::SnapdCache => {
            return Some(Entry::Sweep {
                files: 0,
                part,
                size: None,
            });
        }
        Part::AptCache | Part::Packages | Part::Snaps | Part::Journal => return None,
    }
    (tally.files > 0).then_some(Entry::Sweep {
        files: tally.files,
        part,
        size: Some(if tally.complete {
            CacheSize::Exact(tally.bytes)
        } else {
            CacheSize::AtLeast(tally.bytes)
        }),
    })
}

/// The files a walk matched so far, and whether it read everything.
struct Tally {
    bytes: u64,
    complete: bool,
    files: usize,
    /// Directory entries read, bounded by [`MAX_FILES`].
    read: usize,
}

impl Tally {
    /// Counts the regular files at `depth` (1 for `dir`'s own) to `max_depth`
    /// that `matches` by name, depth and metadata, as `find -xdev -maxdepth
    /// max_depth -type f` visits them: no link is followed, and no directory
    /// on another device than `device` is entered.
    fn walk(
        &mut self,
        dir: &Path,
        depth: usize,
        max_depth: usize,
        device: u64,
        matches: &impl Fn(&[u8], usize, &fs::Metadata) -> bool,
    ) {
        let Ok(entries) = fs::read_dir(dir) else {
            self.complete = false;
            return;
        };
        for entry in entries {
            self.read += 1;
            if self.read > MAX_FILES {
                self.complete = false;
                return;
            }
            // `DirEntry::metadata` does not follow a link.
            let Ok((entry, metadata)) = entry.and_then(|entry| {
                let metadata = entry.metadata()?;
                Ok((entry, metadata))
            }) else {
                self.complete = false;
                continue;
            };
            let name = entry.file_name();
            let name = name.as_encoded_bytes();
            if metadata.is_file() {
                if matches(name, depth, &metadata) {
                    self.files += 1;
                    self.bytes = self.bytes.saturating_add(metadata.len());
                }
            } else if metadata.is_dir()
                && depth < max_depth
                && !(depth == 1 && name == JOURNAL.as_bytes())
                && identity(&metadata).is_some_and(|(_, dev)| dev == device)
            {
                self.walk(&entry.path(), depth + 1, max_depth, device, matches);
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests;
