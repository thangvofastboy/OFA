//! The config folder OFA gave each Claude agent it started, by the pane it
//! runs in: the surest answer to which profile a session runs under, as OFA
//! exported it itself. Kept for this process only, within a fixed bound.
//!
//! Herdr reuses pane ids, and a restarted daemon may hand out the same pane
//! and terminal ids again, so a record names the pane's terminal and the
//! daemon's boot, and is only taken for that same pair. Each window tells
//! this module the boot it shows (`observe_boot`); a record is stamped with
//! the boot known when it is made. Records of panes the daemon no longer
//! lists, or of a daemon that restarted, are also dropped.
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

/// The most launches remembered; the oldest is forgotten first.
const MAX_LAUNCHES: usize = 256;

#[derive(Debug)]
struct Launch {
    /// The daemon's boot when the agent started; `None` when no window had
    /// shown that daemon yet, which no lookup matches.
    boot_id: Option<String>,
    config_dir: PathBuf,
    pane_id: String,
    /// The client socket of the daemon the pane is in: pane ids are only
    /// unique within one daemon.
    socket: PathBuf,
    /// The terminal the agent was started in.
    terminal_id: String,
}

static LAUNCHES: Mutex<VecDeque<Launch>> = Mutex::new(VecDeque::new());

/// The boot each daemon socket showed last, as windows saw it. One entry
/// per daemon a window connects to, so it stays small.
static BOOTS: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());

/// The most daemons whose boot is kept.
const MAX_BOOTS: usize = 64;

fn launches() -> std::sync::MutexGuard<'static, VecDeque<Launch>> {
    LAUNCHES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Remembers that the agent OFA started in `pane_id`'s terminal
/// `terminal_id`, of the daemon at `socket`, runs with `config_dir` as its
/// `CLAUDE_CONFIG_DIR`.
pub(crate) fn record(socket: PathBuf, pane_id: String, terminal_id: String, config_dir: PathBuf) {
    let boot_id = BOOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(known, _)| *known == socket)
        .map(|(_, boot)| boot.clone());
    let mut launches = launches();
    launches.retain(|launch| launch.socket != socket || launch.pane_id != pane_id);
    if launches.len() >= MAX_LAUNCHES {
        launches.pop_front();
    }
    launches.push_back(Launch {
        boot_id,
        config_dir,
        pane_id,
        socket,
        terminal_id,
    });
}

/// The config folder OFA started `pane_id`'s agent with, while the pane
/// still runs the terminal it was started in, under daemon boot `boot_id`.
pub(crate) fn config_dir(
    socket: &Path,
    pane_id: &str,
    terminal_id: &str,
    boot_id: &str,
) -> Option<PathBuf> {
    launches()
        .iter()
        .find(|launch| {
            launch.socket == socket
                && launch.pane_id == pane_id
                && launch.terminal_id == terminal_id
                && launch.boot_id.as_deref() == Some(boot_id)
        })
        .map(|launch| launch.config_dir.clone())
}

/// Drops `socket`'s records of panes not in `panes`, the daemon's panes now.
pub(crate) fn retain<'a>(socket: &Path, panes: impl IntoIterator<Item = &'a str>) {
    let panes: Vec<&str> = panes.into_iter().collect();
    launches().retain(|launch| launch.socket != socket || panes.contains(&launch.pane_id.as_str()));
}

/// Drops every record of `socket`, whose daemon restarted.
pub(crate) fn forget(socket: &Path) {
    launches().retain(|launch| launch.socket != socket);
}

/// Notes that the daemon at `socket` runs boot `boot_id`, as a window shows
/// it. A different boot than the last one seen drops the socket's records.
pub(crate) fn observe_boot(socket: PathBuf, boot_id: &str) {
    let mut boots = BOOTS.lock().unwrap_or_else(PoisonError::into_inner);
    match boots.iter_mut().find(|(known, _)| *known == socket) {
        Some((_, boot)) if boot == boot_id => {}
        Some((_, boot)) => {
            *boot = boot_id.to_owned();
            drop(boots);
            forget(&socket);
        }
        None => {
            if boots.len() >= MAX_BOOTS {
                boots.remove(0);
            }
            boots.push((socket, boot_id.to_owned()));
        }
    }
}
