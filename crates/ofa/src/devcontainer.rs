//! The sandbox a gate's check command runs in when `[sandbox] image` is set:
//! a container that exists for that one command, with the checkout mounted at
//! `/workspace`, so the command cannot change anything else on the host.
//! Off by default; the checks then run through the host's shell as before.

use std::sync::Mutex;

#[cfg(test)]
mod tests;

/// Memory and CPU caps for each sandbox, when the config sets them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sandbox {
    pub(crate) image: String,
    pub(crate) memory_mb: Option<u64>,
    pub(crate) cpus: Option<f32>,
}

static ACTIVE: Mutex<Option<Sandbox>> = Mutex::new(None);

/// Makes `sandbox` the one checks run in from now on; `None` runs them on the host.
pub(crate) fn set(sandbox: Option<Sandbox>) {
    if let Ok(mut active) = ACTIVE.lock() {
        *active = sandbox;
    }
}

pub(crate) fn current() -> Option<Sandbox> {
    ACTIVE.lock().ok()?.clone()
}

impl Sandbox {
    /// The arguments of `docker run` that run `command` in a fresh container,
    /// or none when the checkout's path has a comma or quote, which `--mount`
    /// would read as options.
    pub(crate) fn run_args(&self, worktree: &str, command: &str) -> Option<Vec<String>> {
        if worktree.contains([',', '"']) {
            return None;
        }
        let mut args = vec![
            "run".to_owned(),
            "--rm".to_owned(),
            "--workdir".to_owned(),
            "/workspace".to_owned(),
            "--mount".to_owned(),
            format!("type=bind,source={worktree},target=/workspace"),
            "-e".to_owned(),
            "CI=1".to_owned(),
        ];
        if let Some(memory) = self.memory_mb {
            args.push(format!("--memory={memory}m"));
        }
        if let Some(cpus) = self.cpus {
            args.push(format!("--cpus={cpus:.2}"));
        }
        args.extend([
            self.image.clone(),
            "sh".to_owned(),
            "-c".to_owned(),
            command.to_owned(),
        ]);
        Some(args)
    }
}
