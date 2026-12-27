#![allow(clippy::unwrap_used)]
use super::*;
// The test files below share these modules' names.
use super::{
    Item as RemoteItem, docker as docker_mod, parse as parse_mod, removal as removal_mod,
    scan as scan_mod, script as script_mod, table as table_mod,
};

mod device_id;
#[cfg(target_os = "linux")]
mod device_script;
mod docker;
#[cfg(target_os = "linux")]
mod docker_fake;
#[cfg(target_os = "linux")]
mod docker_remove;
#[cfg(target_os = "linux")]
mod docker_script;
mod parse;
mod removal;
#[cfg(target_os = "linux")]
mod remove_cancel;
#[cfg(target_os = "linux")]
mod remove_fake;
#[cfg(target_os = "linux")]
mod remove_input;
#[cfg(target_os = "linux")]
mod remove_rm;
#[cfg(target_os = "linux")]
mod remove_script;
mod scan;
#[cfg(target_os = "linux")]
mod script;
mod table;

/// One output record: each field NUL-terminated, as the scripts print it.
fn record(fields: &[&str]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for field in fields {
        bytes.extend_from_slice(field.as_bytes());
        bytes.push(0);
    }
    bytes
}

/// The id the fake and sandboxed devices name themselves by.
const TEST_ID: &str = "0123456789abcdef0123456789abcdef";

fn test_id() -> DeviceId {
    DeviceId::parse(TEST_ID).unwrap()
}

/// The id lines making a sandboxed script read `TEST_ID` as its machine
/// id from a file under `dir`, with no boot id, instead of this machine's.
#[cfg(target_os = "linux")]
fn test_id_files(dir: &std::path::Path) -> String {
    let file = dir.join("machine-id");
    std::fs::write(&file, format!("{TEST_ID}\n")).unwrap();
    id_files(&file, &dir.join("no-boot-id"))
}

/// The id lines reading the machine id from `machine` and the boot id from
/// `boot`.
#[cfg(target_os = "linux")]
fn id_files(machine: &std::path::Path, boot: &std::path::Path) -> String {
    let quote = |path: &std::path::Path| herdr_client::shell_quote(&path.to_string_lossy());
    format!(
        "machine_id_file={}\nboot_id_file={}\n",
        quote(machine),
        quote(boot)
    )
}

/// Records joined in order.
fn records(all: &[&[&str]]) -> Vec<u8> {
    all.iter().flat_map(|fields| record(fields)).collect()
}

/// The row the table names `name`, and its number.
fn row(name: &str) -> (usize, table_mod::Row) {
    table_mod::rows()
        .into_iter()
        .enumerate()
        .find(|(_, row)| row.name == name)
        .unwrap()
}

/// A fake program `name` in `bin` running `body` under `/bin/sh`.
#[cfg(target_os = "linux")]
fn tool(bin: &std::path::Path, name: &str, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = bin.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// What a script run on this machine starts with: `HOME` at `home`, the
/// fakes in `bin` first on `PATH`, and none of the cache or Docker
/// variables of whoever runs the tests. Unless the test brought its own,
/// `docker` is a fake that fails, so no test ever reaches this machine's
/// real Docker daemon.
#[cfg(target_os = "linux")]
fn sandbox_prefix(home: &std::path::Path, bin: &std::path::Path) -> String {
    if !bin.join("docker").exists() {
        tool(bin, "docker", "exit 127");
    }
    format!(
        "set -eu\nHOME={}\nexport HOME\nPATH={}:\"$PATH\"\nexport PATH\nunset XDG_CACHE_HOME CARGO_HOME GOCACHE PIP_CACHE_DIR GRADLE_USER_HOME npm_config_cache NPM_CONFIG_CACHE DOCKER_HOST DOCKER_CONTEXT DOCKER_CONFIG\n",
        herdr_client::shell_quote(&home.to_string_lossy()),
        herdr_client::shell_quote(&bin.to_string_lossy()),
    )
}

/// Runs `script` on this machine, cancelled if it is still going after a
/// minute: heartbeats keep a stuck script past the idle limit, so the idle
/// limit alone does not bound a test.
#[cfg(target_os = "linux")]
fn run_bounded(script: &str, input: &[u8], raw: &mut Vec<u8>, idle: std::time::Duration) {
    use std::{
        sync::{
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        thread,
        time::Duration,
    };
    let cancel = AtomicBool::new(false);
    let (finished, waiting) = mpsc::channel::<()>();
    let cancel_at = &cancel;
    thread::scope(|scope| {
        scope.spawn(move || {
            if waiting.recv_timeout(Duration::from_secs(60)) == Err(mpsc::RecvTimeoutError::Timeout)
            {
                cancel_at.store(true, Ordering::Relaxed);
            }
        });
        // Dropped on return or unwind, which wakes the watcher at once.
        let _finished = finished;
        let limits = herdr_client::ScriptLimits {
            output: 1024 * 1024,
            idle,
        };
        herdr_client::run_script(
            herdr_client::ScriptHost::Local,
            script,
            input,
            &mut *raw,
            limits,
            &cancel,
        )
        .unwrap();
    });
}
