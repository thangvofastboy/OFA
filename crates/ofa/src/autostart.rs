//! Start at boot (Linux): the `ofa --headless` systemd user service. A .deb
//! ships the unit disabled in `/usr/share/systemd/user`; any other install
//! gets one in the user's config naming its own program. Only the Settings
//! confirm turns it on, and it keeps that confirmation, with the switch that
//! lets remote control answer before login, in `<state_dir>/autostart.json`:
//! a unit enabled by hand starts the service, but remote control then waits
//! for login.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[cfg(all(test, target_os = "linux"))]
mod tests;

#[cfg(target_os = "linux")]
pub(crate) use linux::*;

/// Where the service's unit comes from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Unit {
    /// None yet; turning it on writes one.
    Missing,
    /// The one a package installed.
    Packaged,
    /// The one OFA wrote, starting `exec`, which may since have moved.
    User { exec: PathBuf, exists: bool },
}

/// The service as `ofa autostart status` and Settings show it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Status {
    pub(crate) active: bool,
    /// Whether the Settings confirm turned it on.
    pub(crate) confirmed: bool,
    pub(crate) enabled: bool,
    /// Whether logind keeps the user's services after the last logout;
    /// `None` when it could not be read.
    pub(crate) linger: Option<bool>,
    /// Whether remote control answers before login: the confirm and its switch.
    pub(crate) remote_before_login: bool,
    pub(crate) unit: Unit,
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{Status, Unit};
    use serde::{Deserialize, Serialize};
    use std::{
        path::{Path, PathBuf},
        time::Duration,
    };

    pub(crate) const UNIT: &str = "ofa.service";
    const PACKAGED: &str = "/usr/share/systemd/user/ofa.service";
    const FILE: &str = "autostart.json";
    const MAX_FILE: u64 = 1024;
    const TIMEOUT: Duration = Duration::from_secs(10);
    const MAX_OUTPUT: usize = 4096;
    /// The unit a package ships; a user unit is the same but for its program.
    const SHIPPED: &str = include_str!("../../../scripts/release/ofa.service");
    const SHIPPED_EXEC: &str = "ExecStart=/usr/bin/ofa --headless";

    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        // keep-sorted start
        #[error("{command} failed: {complaint}")]
        Failed { command: String, complaint: String },
        #[error("No home folder to keep the user unit in")]
        NoHome,
        #[error("OFA could not find its own program")]
        NoProgram(#[source] std::io::Error),
        #[error("Could not run {command}")]
        Run {
            command: String,
            #[source]
            source: crate::process::Error,
        },
        #[error("A systemd unit cannot start {path}")]
        Unquotable { path: PathBuf },
        #[error("Could not keep {path}")]
        Write {
            path: PathBuf,
            #[source]
            source: std::io::Error,
        },
        // keep-sorted end
    }

    pub type Result<T> = std::result::Result<T, Error>;

    /// What the Settings confirm keeps.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default)]
    pub(crate) struct Saved {
        pub(crate) confirmed: bool,
        /// The confirm's switch, on by default.
        pub(crate) remote_before_login: bool,
    }

    impl Default for Saved {
        fn default() -> Self {
            Self {
                confirmed: false,
                remote_before_login: true,
            }
        }
    }

    impl Saved {
        /// Whether remote control answers before login.
        pub(crate) fn remote_before_login(self) -> bool {
            self.confirmed && self.remote_before_login
        }
    }

    /// The kept confirmation; a missing or unreadable file is no confirmation.
    pub(crate) fn saved(state_dir: &Path) -> Saved {
        let path = state_dir.join(FILE);
        match crate::state_file::read(&path, MAX_FILE) {
            Ok(Some(bytes)) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                tracing::warn!(%error, "autostart.json is not valid; start at boot reads as off");
                Saved::default()
            }),
            Ok(None) => Saved::default(),
            Err(error) => {
                tracing::warn!(%error, "autostart.json could not be read");
                Saved::default()
            }
        }
    }

    pub(crate) fn save(state_dir: &Path, saved: Saved) -> Result<()> {
        let path = state_dir.join(FILE);
        crate::state_file::write(&path, &saved).map_err(|error| {
            let source = match error {
                crate::Error::Io(source) => source,
                other => std::io::Error::other(other),
            };
            Error::Write { path, source }
        })
    }

    /// Reads the unit, systemd and logind. Runs programs: call it off the UI thread.
    pub(crate) fn status(state_dir: Option<&Path>) -> Status {
        let saved = state_dir.map(saved).unwrap_or_default();
        let answer = |program: &str, args: &[&str]| {
            crate::process::run_bounded(program, args, [("", ""); 0], "", TIMEOUT, MAX_OUTPUT)
                .ok()
                .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        };
        let uid = rustix::process::getuid().as_raw().to_string();
        Status {
            active: answer("systemctl", &["--user", "is-active", UNIT]).as_deref()
                == Some("active"),
            confirmed: saved.confirmed,
            enabled: answer("systemctl", &["--user", "is-enabled", UNIT]).as_deref()
                == Some("enabled"),
            linger: match answer("loginctl", &["show-user", &uid, "-p", "Linger", "--value"])
                .as_deref()
            {
                Some("yes") => Some(true),
                Some("no") => Some(false),
                _ => None,
            },
            remote_before_login: saved.remote_before_login(),
            unit: unit(user_unit().as_deref(), Path::new(PACKAGED)),
        }
    }

    /// Writes a user unit when no package shipped one, enables the service
    /// for the next boot (not now: this window may already be it, after a
    /// hand-off), and keeps the confirmation.
    pub(crate) fn enable(state_dir: &Path, remote_before_login: bool) -> Result<()> {
        if !Path::new(PACKAGED).exists() {
            let path = user_unit().ok_or(Error::NoHome)?;
            let program = match std::env::var_os("APPIMAGE") {
                Some(image) => PathBuf::from(image),
                None => std::env::current_exe().map_err(Error::NoProgram)?,
            };
            let text = unit_text(&program).ok_or(Error::Unquotable { path: program })?;
            write_unit(&path, &text)?;
            systemctl(&["daemon-reload"])?;
        }
        systemctl(&["enable", UNIT])?;
        save(
            state_dir,
            Saved {
                confirmed: true,
                remote_before_login,
            },
        )
    }

    /// Disables the service: it keeps running until the next logout or
    /// reboot. The confirmation is cleared first, so a failure leaves it off.
    pub(crate) fn disable(state_dir: &Path) -> Result<()> {
        let kept = saved(state_dir);
        save(
            state_dir,
            Saved {
                confirmed: false,
                ..kept
            },
        )?;
        systemctl(&["disable", UNIT])
    }

    /// Stops the service now, which ends this app when it is the service.
    pub(crate) fn stop_now() -> Result<()> {
        systemctl(&["stop", UNIT])
    }

    /// The command that keeps the user's services after logout, for the
    /// user to run; OFA never runs it.
    pub(crate) const LINGER_COMMAND: &str = "loginctl enable-linger";

    fn systemctl(args: &[&str]) -> Result<()> {
        let mut all = vec!["--user"];
        all.extend_from_slice(args);
        let command = format!("systemctl {}", all.join(" "));
        let output =
            crate::process::run_bounded("systemctl", &all, [("", ""); 0], "", TIMEOUT, MAX_OUTPUT)
                .map_err(|source| Error::Run {
                    command: command.clone(),
                    source,
                })?;
        if output.status.success() {
            return Ok(());
        }
        Err(Error::Failed {
            command,
            complaint: crate::process::complaint(&output.stderr),
        })
    }

    fn write_unit(path: &Path, text: &str) -> Result<()> {
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(path, text));
        written.map_err(|source| Error::Write {
            path: path.to_owned(),
            source,
        })
    }

    /// `~/.config/systemd/user/ofa.service`, or under `XDG_CONFIG_HOME`.
    fn user_unit() -> Option<PathBuf> {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|home| !home.is_empty())
                    .map(|home| PathBuf::from(home).join(".config"))
            })?;
        Some(config.join("systemd/user").join(UNIT))
    }

    /// Which unit systemd would use: the user's own over a package's.
    pub(super) fn unit(user: Option<&Path>, packaged: &Path) -> Unit {
        let text = user.and_then(|path| std::fs::read_to_string(path).ok());
        if let Some(exec) = text.as_deref().and_then(exec_of) {
            let exists = exec.exists();
            return Unit::User { exec, exists };
        }
        if packaged.exists() {
            return Unit::Packaged;
        }
        Unit::Missing
    }

    /// The shipped unit, starting `program` instead.
    pub(super) fn unit_text(program: &Path) -> Option<String> {
        let exec = format!("ExecStart={} --headless", quoted(program)?);
        Some(SHIPPED.replacen(SHIPPED_EXEC, &exec, 1))
    }

    /// `path` as one systemd command-line word, or `None` when it cannot be one.
    pub(super) fn quoted(path: &Path) -> Option<String> {
        let text = path
            .to_str()
            .filter(|text| path.is_absolute() && !text.is_empty())?;
        if text.chars().any(char::is_control) {
            return None;
        }
        let mut word = String::from("\"");
        for character in text.chars() {
            match character {
                '\\' => word.push_str("\\\\"),
                '"' => word.push_str("\\\""),
                '%' => word.push_str("%%"),
                '$' => word.push_str("$$"),
                other => word.push(other),
            }
        }
        word.push('"');
        Some(word)
    }

    /// The program a unit's `ExecStart` starts, as [`quoted`] wrote it.
    pub(super) fn exec_of(text: &str) -> Option<PathBuf> {
        let line = text
            .lines()
            .find_map(|line| line.trim().strip_prefix("ExecStart="))?;
        let Some(rest) = line.strip_prefix('"') else {
            return line.split_whitespace().next().map(PathBuf::from);
        };
        let mut program = String::new();
        let mut characters = rest.chars();
        while let Some(character) = characters.next() {
            match character {
                '"' => return Some(PathBuf::from(program)),
                '\\' => program.push(characters.next()?),
                '%' | '$' => {
                    let next = characters.next()?;
                    if next != character {
                        return None;
                    }
                    program.push(character);
                }
                other => program.push(other),
            }
        }
        None
    }

    #[cfg(test)]
    pub(super) const SHIPPED_FOR_TESTS: &str = SHIPPED;
}
