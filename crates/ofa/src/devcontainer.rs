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
    ///
    /// `name` lets the caller remove the container after a timeout or cancel.
    /// `owner` is the checkout's owner: the container runs as that user, so
    /// files it writes stay the owner's, and with no capabilities and no way
    /// to gain privileges.
    pub(crate) fn run_args(
        &self,
        worktree: &str,
        command: &str,
        name: &str,
        owner: Option<(u32, u32)>,
    ) -> Option<Vec<String>> {
        if worktree.contains([',', '"']) {
            return None;
        }
        let mut args = vec![
            "run".to_owned(),
            "--rm".to_owned(),
            "--init".to_owned(),
            "--name".to_owned(),
            name.to_owned(),
            "--cap-drop=ALL".to_owned(),
            "--security-opt=no-new-privileges".to_owned(),
            "--workdir".to_owned(),
            "/workspace".to_owned(),
            "--mount".to_owned(),
            format!("type=bind,source={worktree},target=/workspace"),
            "-e".to_owned(),
            "CI=1".to_owned(),
            // A non-root user has no home in the image.
            "-e".to_owned(),
            "HOME=/tmp".to_owned(),
        ];
        if let Some((uid, gid)) = owner {
            args.push("--user".to_owned());
            args.push(format!("{uid}:{gid}"));
        }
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
