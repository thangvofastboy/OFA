//! The line a host's tab runs: `ssh` with the options its login method needs.
//! A saved password reaches ssh through `SSH_ASKPASS`, from a private file
//! that the askpass script deletes once it has read it.
use super::{Auth, Error, Host, Result};
use herdr_client::shell_quote;
use secrecy::{ExposeSecret, SecretString};
use std::path::Path;

/// The directory under the state directory that holds the askpass script and
/// the one-use password files.
const DIR: &str = "ssh-askpass";
const SCRIPT: &str = "askpass.sh";
const SECRET_VAR: &str = "OFA_SSH_SECRET";

/// What the host's tab runs, as one shell line.
pub(crate) struct Launch {
    pub(crate) command: String,
    /// The password file the command reads, which the command removes.
    pub(crate) secret: Option<std::path::PathBuf>,
}

/// The line that opens `host`. `dir` is the state directory; a password is
/// written there for the one login and removed after it. `password` is
/// needed only for `Auth::Password`.
pub(crate) fn launch_for(
    host: &Host,
    password: Option<&SecretString>,
    dir: &Path,
) -> Result<Launch> {
    host.validate()?;
    let destination = format!("{}@{}", host.user, host.address);
    let mut args = vec!["ssh".to_owned(), "-p".to_owned(), host.port.to_string()];
    let mut prefix = String::new();
    let mut cleanup = String::new();
    let mut secret = None;
    match &host.auth {
        Auth::Agent => {}
        Auth::Key { path } => {
            args.extend(["-i".to_owned(), path.display().to_string()]);
            args.extend(["-o".to_owned(), "IdentitiesOnly=yes".to_owned()]);
        }
        Auth::KeyboardInteractive => {
            args.extend([
                "-o".to_owned(),
                "PreferredAuthentications=keyboard-interactive".to_owned(),
            ]);
        }
        Auth::Password => {
            let password = password.ok_or(Error::PasswordMissing)?;
            let script = write_script(dir)?;
            let file = write_secret(dir, password)?;
            prefix = format!(
                "env SSH_ASKPASS={} SSH_ASKPASS_REQUIRE=force {SECRET_VAR}={} ",
                shell_quote(&script.display().to_string()),
                shell_quote(&file.display().to_string()),
            );
            cleanup = format!("; rm -f -- {}", shell_quote(&file.display().to_string()));
            secret = Some(file);
            args.extend([
                "-o".to_owned(),
                "PubkeyAuthentication=no".to_owned(),
                "-o".to_owned(),
                "PreferredAuthentications=password".to_owned(),
            ]);
        }
    }
    args.push("--".to_owned());
    args.push(destination);
    let quoted: Vec<String> = args.iter().map(|arg| shell_quote(arg)).collect();
    Ok(Launch {
        command: format!("{prefix}{}{cleanup}", quoted.join(" ")),
        secret,
    })
}

/// Writes the password to a new file only this user can read.
#[cfg(unix)]
fn write_secret(dir: &Path, password: &SecretString) -> Result<std::path::PathBuf> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let dir = dir.join(DIR);
    let io = |action, source| Error::Io {
        action,
        path: dir.clone(),
        source,
    };
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .map_err(|source| io("created", source))?;
    let path = dir.join(format!("{}.secret", super::new_id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|source| io("created", source))?;
    file.write_all(password.expose_secret().as_bytes())
        .map_err(|source| io("written", source))?;
    Ok(path)
}

#[cfg(not(unix))]
fn write_secret(_dir: &Path, _password: &SecretString) -> Result<std::path::PathBuf> {
    Err(Error::PasswordUnsupported)
}

/// The askpass script: prints the password file once, then deletes it.
#[cfg(unix)]
fn write_script(dir: &Path) -> Result<std::path::PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let dir = dir.join(DIR);
    let path = dir.join(SCRIPT);
    // Only the password prompt gets the password. Other prompts, such as the
    // host-key question, go to the terminal. The password file stays until
    // the command's own `rm` after ssh exits.
    let body = format!(
        "#!/bin/sh\ncase \"$1\" in\n  *assword*) cat -- \"${SECRET_VAR}\" ;;\n  *) printf '%s ' \"$1\" > /dev/tty && read -r answer < /dev/tty && printf '%s\\n' \"$answer\" ;;\nesac\n"
    );
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .and_then(|()| std::fs::write(&path, body))
        .and_then(|()| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)))
        .map_err(|source| Error::Io {
            action: "written",
            path: path.clone(),
            source,
        })?;
    Ok(path)
}

#[cfg(not(unix))]
fn write_script(_dir: &Path) -> Result<std::path::PathBuf> {
    Err(Error::PasswordUnsupported)
}
