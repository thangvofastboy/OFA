//! The programs running now, read once per scan from `/proc`, so a cache in
//! use starts unticked. Matching names the tools in the table, never the
//! cache folders, and a false match only leaves an entry unticked.

use super::table::Running;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// The most processes read.
const MAX_PROCESSES: usize = 4096;
/// The most of one command line read, in bytes.
const MAX_COMMAND_LINE: u64 = 32 * 1024;
/// `comm` holds at most 16 bytes; a longer read is not a process name.
const MAX_COMM: u64 = 64;
/// `stat` is one short line; its state comes early.
const MAX_STAT: u64 = 4096;

/// One running process: its name, its arguments, lossily decoded, and the
/// folder it works in when it may be read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::cleanup) struct Process {
    pub(in crate::cleanup) args: Vec<String>,
    pub(in crate::cleanup) comm: String,
    pub(in crate::cleanup) cwd: Option<PathBuf>,
}

/// The processes listed under `proc`.
pub(in crate::cleanup) fn processes(proc: &Path, cancelled: &impl Fn() -> bool) -> Vec<Process> {
    processes_within(proc, MAX_PROCESSES, cancelled)
}

/// [`processes`], reading at most `max` of them. One that ends while it is
/// read is left out. One in uninterruptible sleep still runs, but its
/// command line can block a reader until it wakes, so only its name and
/// folder are read.
pub(in crate::cleanup) fn processes_within(
    proc: &Path,
    max: usize,
    cancelled: &impl Fn() -> bool,
) -> Vec<Process> {
    let Ok(entries) = fs::read_dir(proc) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let numeric = entries.flatten().filter(|entry| {
        let name = entry.file_name();
        let name = name.as_encoded_bytes();
        !name.is_empty() && name.iter().all(u8::is_ascii_digit)
    });
    for entry in numeric.take(max) {
        if cancelled() {
            break;
        }
        found.extend(process(&entry.path()));
    }
    found
}

fn process(dir: &Path) -> Option<Process> {
    let stat = read_bounded(&dir.join("stat"), MAX_STAT)?;
    let comm = read_bounded(&dir.join("comm"), MAX_COMM)?;
    let cmdline = if state(&stat)? == b'D' {
        Vec::new()
    } else {
        read_bounded(&dir.join("cmdline"), MAX_COMMAND_LINE)?
    };
    Some(Process {
        args: cmdline
            .split(|byte| *byte == 0)
            .filter(|arg| !arg.is_empty())
            .map(|arg| String::from_utf8_lossy(arg).into_owned())
            .collect(),
        comm: String::from_utf8_lossy(&comm).trim_end().to_owned(),
        cwd: fs::read_link(dir.join("cwd")).ok(),
    })
}

/// The state letter in a `stat` line, which follows the name in
/// parentheses; the name may hold `)` itself, so the last one ends it.
pub(in crate::cleanup) fn state(stat: &[u8]) -> Option<u8> {
    let end = stat.iter().rposition(|byte| *byte == b')')?;
    stat[end + 1..]
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
}

fn read_bounded(path: &Path, max: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(max)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

impl Running {
    pub(in crate::cleanup) fn matches(self, process: &Process) -> bool {
        match self {
            Self::Contains(text) => process.args.iter().any(|arg| arg.contains(text)),
            Self::Program(name) => std::iter::once(&process.comm)
                .chain(&process.args)
                .any(|text| named(text, name)),
        }
    }
}

/// Whether `text`, or its first word, is `name` or a path to it. npm 7 and
/// later retitle themselves `npm install foo`, one argument with spaces.
fn named(text: &str, name: &str) -> bool {
    let is = |word: &str| Path::new(word).file_name().is_some_and(|file| file == name);
    is(text) || text.split(' ').next().is_some_and(is)
}

/// Whether any of `running` runs among `processes`.
pub(in crate::cleanup) fn any_running(running: &[Running], processes: &[Process]) -> bool {
    running
        .iter()
        .any(|program| processes.iter().any(|process| program.matches(process)))
}
