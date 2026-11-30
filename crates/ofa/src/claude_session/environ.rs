//! `CLAUDE_CONFIG_DIR` as a running `claude` process has it, read from
//! `/proc/<pid>/environ` on Linux. Approved by the user on 2026-11-30 for
//! this one variable: every other variable is skipped as it is scanned and
//! never kept, as they may hold secrets. The read is bounded, and an
//! environment past the bound is refused rather than read in part.
use std::path::PathBuf;

/// The largest environment read. Linux caps a process's arguments and
/// environment together at a quarter of its stack limit, 2 MiB by default.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const MAX_ENVIRON: u64 = 2 * 1024 * 1024;

const NAME: &[u8] = b"CLAUDE_CONFIG_DIR=";

/// What a process's environment says of its config folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProcessConfig {
    /// Set to this folder.
    Dir(PathBuf),
    /// Not set (or empty): Claude Code's default folder.
    Unset,
}

/// The config folder in an `environ` file's bytes: NUL-separated
/// `NAME=value` pairs. The last setting wins, as `getenv` reads it.
/// `None` for an empty file, which a process the reader may not see (or a
/// kernel thread) shows, and for a relative folder, which would resolve
/// against this app's own directory rather than the process's.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn config_in(bytes: &[u8]) -> Option<ProcessConfig> {
    if bytes.is_empty() {
        return None;
    }
    let value = bytes
        .split(|b| *b == 0)
        .filter_map(|pair| pair.strip_prefix(NAME))
        .next_back();
    match value {
        Some(value) if !value.is_empty() => {
            let dir = path_of(value);
            dir.is_absolute().then_some(ProcessConfig::Dir(dir))
        }
        _ => Some(ProcessConfig::Unset),
    }
}

#[cfg(unix)]
fn path_of(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
fn path_of(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

/// The longest process name Linux keeps in `comm`.
#[cfg(target_os = "linux")]
const MAX_COMM: usize = 15;

/// `pid`'s config folder, or `None` when its environment cannot be read
/// (another user's process, gone, or past the bound). `name` is what Herdr
/// called the process: `comm` is read again after the environment, and a
/// pid that names another process by then (it ended and was reused) gives
/// nothing.
#[cfg(target_os = "linux")]
pub(crate) fn read(pid: u32, name: &str) -> Option<ProcessConfig> {
    use std::io::Read;
    let file = std::fs::File::open(format!("/proc/{pid}/environ")).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_ENVIRON + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_ENVIRON {
        return None;
    }
    let config = config_in(&bytes)?;
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let expected: String = name.chars().take(MAX_COMM).collect();
    (comm.trim_end_matches('\n') == expected).then_some(config)
}
