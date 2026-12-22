//! Single-prompt `pkexec` helper and Linux Polkit policy for system cleanups.
//! All command arguments are validated before invoking `pkexec` and re-validated
//! inside the helper script using strict POSIX regexes and absolute tool paths.

use super::system::{
    FIND, Part,
    sweep::{sweep_dir, sweep_find_args},
    valid_package, valid_revision, valid_snap,
};
use std::{
    fs,
    io::{self, Read},
    path::Path,
    sync::LazyLock,
};

pub(crate) const ACTION_ID: &str = "io.github.thangvofastboy.ofa.cleanup";
pub(crate) const HELPER_PATH: &str = "/usr/local/libexec/ofa-cleanup-helper";
pub(crate) const POLICY_PATH: &str =
    "/usr/share/polkit-1/actions/io.github.thangvofastboy.ofa.cleanup.policy";
pub(crate) const RULES_PATH: &str = "/etc/polkit-1/rules.d/50-ofa-cleanup.rules";
pub(crate) const HELPER_VERSION: &str = "# OFA-CLEANUP-HELPER-V4";
/// What every OFA helper starts with, whatever its version.
const HELPER_MARKER: &str = "# OFA-CLEANUP-HELPER-V";

const REVOKE_SCRIPT: &str = r#"export PATH=/usr/sbin:/usr/bin:/sbin:/bin LC_ALL=C
/bin/rm -f -- /etc/polkit-1/rules.d/50-ofa-cleanup.rules /usr/share/polkit-1/actions/io.github.thangvofastboy.ofa.cleanup.policy /usr/local/libexec/ofa-cleanup-helper"#;

const INSTALL_AND_RUN_SCRIPT: &str = r#"set -e
export PATH=/usr/sbin:/usr/bin:/sbin:/bin LC_ALL=C
helper_src="$1"
policy_src="$2"
rules_src="$3"
shift 3
/usr/bin/install -D -o root -g root -m 0755 "$helper_src" /usr/local/libexec/ofa-cleanup-helper
/usr/bin/install -D -o root -g root -m 0644 "$policy_src" /usr/share/polkit-1/actions/io.github.thangvofastboy.ofa.cleanup.policy
if [ -n "$rules_src" ]; then
    /usr/bin/install -D -o root -g root -m 0644 "$rules_src" /etc/polkit-1/rules.d/50-ofa-cleanup.rules
else
    /bin/rm -f -- /etc/polkit-1/rules.d/50-ofa-cleanup.rules
fi
exec /usr/local/libexec/ofa-cleanup-helper "$@""#;

/// The helper after its version line, up to its loop's first word.
const HELPER_PRELUDE: &str = r#"export PATH=/usr/sbin:/usr/bin:/sbin:/bin
export LC_ALL=C
cd / || exit 1

valid_pkg() {
    printf '%s' "$1" | /bin/grep -Ezq '^[a-z0-9][a-z0-9+.-]{0,127}(:[a-z0-9-]{1,32})?$'
}

valid_snap() {
    printf '%s' "$1" | /bin/grep -Ezq '^[a-z0-9]([a-z0-9-]{0,38}[a-z0-9])?(_[a-z0-9]{1,10})?$'
}

valid_rev() {
    printf '%s' "$1" | /bin/grep -Ezq '^x?[0-9]{1,20}$'
}

# A sweep runs only in a real directory root owns, never through a link.
root_dir() {
    [ -d "$1" ] && [ ! -L "$1" ] && [ "$(/usr/bin/stat -c %u "$1")" = 0 ]
}

if [ "$#" -eq 0 ]; then
    echo "ofa-cleanup-helper: no operations requested" >&2
    exit 2
fi

rc=0
"#;

/// The loop's arms for the ops that run as they are read.
const HELPER_ARMS: &str = r#"while [ "$#" -gt 0 ]; do
    case "$1" in
        --apt-clean)
            shift
            /usr/bin/apt-get clean || rc=$?
            ;;
        --journal-vacuum)
            shift
            /usr/bin/journalctl --vacuum-size=200M || rc=$?
            ;;
        --snap-remove)
            if [ "$#" -lt 3 ]; then
                echo "ofa-cleanup-helper: --snap-remove requires name and revision" >&2
                exit 2
            fi
            snap_name="$2"
            snap_rev="$3"
            shift 3
            if ! valid_snap "$snap_name" || ! valid_rev "$snap_rev"; then
                echo "ofa-cleanup-helper: invalid snap arguments" >&2
                exit 2
            fi
            /usr/bin/snap remove "--revision=$snap_rev" -- "$snap_name" || rc=$?
            ;;
        --dpkg-start)
            shift
            pkgs=""
            pkg_count=0
            while [ "$#" -gt 0 ] && [ "$1" != "--dpkg-end" ]; do
                if ! valid_pkg "$1"; then
                    echo "ofa-cleanup-helper: invalid package name" >&2
                    exit 2
                fi
                pkgs="${pkgs:+$pkgs }$1"
                pkg_count=$((pkg_count + 1))
                shift
            done
            if [ "$#" -eq 0 ] || [ "$1" != "--dpkg-end" ] || [ "$pkg_count" -eq 0 ]; then
                echo "ofa-cleanup-helper: malformed dpkg package list" >&2
                exit 2
            fi
            shift
            set -f
            # Every package token passed `valid_pkg` (`^[a-z0-9]...`), so word
            # splitting with globbing disabled yields exact validated names.
            /usr/bin/dpkg --remove -- $pkgs || rc=$?
            set +f
            ;;
"#;

/// The loop's end: any other word stops the helper before a sweep runs.
const HELPER_UNKNOWN: &str = r#"        *)
            echo "ofa-cleanup-helper: unknown argument" >&2
            exit 2
            ;;
    esac
done
"#;

/// The helper: the fixed ops run as their flags are read, and the sweeps,
/// whose flags take no argument, only after every word was read, so a bad
/// word stops it before anything is swept. Each sweep's line is
/// [`sweep_find_args`] on its fixed directory, the same expression the tests
/// run on a temporary one.
static HELPER_SCRIPT: LazyLock<String> = LazyLock::new(|| {
    let sweeps: Vec<(&str, &str, String)> = Part::ALL
        .iter()
        .filter_map(|part| Some((sweep_flag(*part)?, sweep_dir(*part)?, sweep_line(*part)?)))
        .collect();
    let mut script = format!("#!/bin/sh\n{HELPER_VERSION}\n{HELPER_PRELUDE}");
    // Set here, so nothing inherited can ask for a sweep.
    for (flag, ..) in &sweeps {
        script.push_str(&format!("{}=\n", sweep_variable(flag)));
    }
    script.push_str(HELPER_ARMS);
    for (flag, ..) in &sweeps {
        script.push_str(&format!(
            "        {flag})\n            shift\n            {}=1\n            ;;\n",
            sweep_variable(flag)
        ));
    }
    script.push_str(HELPER_UNKNOWN);
    for (flag, dir, line) in &sweeps {
        let dir = quoted(dir);
        script.push_str(&format!(
            "if [ -n \"${variable}\" ]; then\n    if root_dir {dir}; then\n        {line} || rc=$?\n    else\n        echo \"ofa-cleanup-helper: \"{dir}\" is not a directory root owns\" >&2\n        rc=3\n    fi\nfi\n",
            variable = sweep_variable(flag),
        ));
    }
    script.push_str("exit \"$rc\"\n");
    script
});

/// The helper flag that runs `part`'s sweep; `None` for the parts that are
/// not sweeps.
pub(crate) fn sweep_flag(part: Part) -> Option<&'static str> {
    match part {
        Part::RotatedLogs => Some("--rotated-logs"),
        Part::CrashReports => Some("--crash-reports"),
        Part::Coredumps => Some("--coredumps"),
        Part::SnapdCache => Some("--snapd-cache"),
        Part::AptCache | Part::Packages | Part::Snaps | Part::Journal => None,
    }
}

/// The shell variable a sweep's flag sets: `sweep_rotated_logs` for
/// `--rotated-logs`.
fn sweep_variable(flag: &str) -> String {
    format!("sweep_{}", flag.trim_start_matches('-').replace('-', "_"))
}

/// `word` single-quoted for the shell.
fn quoted(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// The line the helper runs for `part`'s sweep: `find` with
/// [`sweep_find_args`] on its fixed directory, each word quoted.
pub(crate) fn sweep_line(part: Part) -> Option<String> {
    let args = sweep_find_args(part, sweep_dir(part)?)?;
    Some(
        std::iter::once(FIND.to_owned())
            .chain(args.iter().map(String::as_str).map(quoted))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// Inline shell body (without `#!`) for `/bin/sh -c` single-prompt batches.
pub(crate) fn inline_batch_script() -> &'static str {
    let script = helper_script();
    script.strip_prefix("#!/bin/sh\n").unwrap_or(script)
}

pub(crate) fn helper_script() -> &'static str {
    HELPER_SCRIPT.as_str()
}

pub(crate) fn install_and_run_script() -> &'static str {
    INSTALL_AND_RUN_SCRIPT
}

pub(crate) fn revoke_script() -> &'static str {
    REVOKE_SCRIPT
}

/// Validates a POSIX login name before embedding it in a Polkit JS rule.
pub(crate) fn valid_username(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first == b'_') {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'_')
}

pub(crate) fn policy_xml() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE policyconfig PUBLIC
 "-//freedesktop//DTD PolicyKit Policy Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/PolicyKit/1/policyconfig.dtd">
<policyconfig>
  <vendor>OFA</vendor>
  <action id="{ACTION_ID}">
    <description>Clean up system caches, old packages, snaps, journal archives, old logs, crash reports, and core dumps</description>
    <message>Authentication is required to run OFA system clean up</message>
    <defaults>
      <allow_any>auth_admin_keep</allow_any>
      <allow_inactive>auth_admin_keep</allow_inactive>
      <allow_active>auth_admin_keep</allow_active>
    </defaults>
    <annotate key="org.freedesktop.policykit.exec.path">{HELPER_PATH}</annotate>
  </action>
</policyconfig>
"#
    )
}

/// The exact helper command lines the remembered rule lets run without a
/// password: the low-risk apt clean and journal vacuum, never package or
/// snap removal or a sweep, which keep `auth_admin_keep`.
pub(crate) fn remembered_command_lines() -> Vec<String> {
    [(true, false), (false, true), (true, true)]
        .into_iter()
        .filter_map(|(apt_clean, journal)| {
            batch_args(&Ops {
                apt_clean,
                journal,
                ..Ops::default()
            })
        })
        .map(|flags| format!("{HELPER_PATH} {}", flags.join(" ")))
        .collect()
}

/// `command_line` is pkexec's argv joined by spaces without quoting, which
/// polkit(8) warns is no security check on its own. An exact match is safe
/// here: the action binds the program to `HELPER_PATH`, and the helper
/// rejects any argument that is not one whole flag, so no other argv that
/// joins to an allowed line does anything but exit 2.
pub(crate) fn rules_js(username: &str) -> Option<String> {
    valid_username(username).then(|| {
        let allowed = remembered_command_lines()
            .iter()
            .map(|line| format!("\"{line}\""))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            r#"polkit.addRule(function(action, subject) {{
    var allowed = [{allowed}];
    if (action.id == "{ACTION_ID}" &&
        subject.user == "{username}" &&
        subject.local &&
        subject.active &&
        allowed.indexOf(action.lookup("command_line")) >= 0) {{
        return polkit.Result.YES;
    }}
}});
"#
        )
    })
}

/// The ops of one combined privileged batch.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Ops<'a> {
    pub(crate) apt_clean: bool,
    pub(crate) journal: bool,
    pub(crate) packages: &'a [String],
    pub(crate) snaps: &'a [(&'a str, &'a str)],
    pub(crate) sweeps: &'a [Part],
}

/// Builds validated helper flags for one combined privileged batch, the
/// sweeps last. Returns `None` if no operations are requested, any
/// identifier is invalid, or a sweep names a part that is not one.
pub(crate) fn batch_args(ops: &Ops<'_>) -> Option<Vec<String>> {
    let mut args = Vec::new();
    if ops.apt_clean {
        args.push("--apt-clean".to_owned());
    }
    if !ops.packages.is_empty() {
        args.push("--dpkg-start".to_owned());
        for pkg in ops.packages {
            if !valid_package(pkg) {
                return None;
            }
            args.push(pkg.clone());
        }
        args.push("--dpkg-end".to_owned());
    }
    for (name, rev) in ops.snaps {
        if !valid_snap(name) || !valid_revision(rev) {
            return None;
        }
        args.push("--snap-remove".to_owned());
        args.push((*name).to_owned());
        args.push((*rev).to_owned());
    }
    if ops.journal {
        args.push("--journal-vacuum".to_owned());
    }
    for part in ops.sweeps {
        args.push(sweep_flag(*part)?.to_owned());
    }
    (!args.is_empty()).then_some(args)
}

fn under(root: &Path, abs: &str) -> std::path::PathBuf {
    root.join(abs.trim_start_matches('/'))
}

/// The version line of the helper installed under `root`, if it is OFA's.
fn installed_helper_version(root: &Path) -> Option<String> {
    let mut file = fs::File::open(under(root, HELPER_PATH)).ok()?;
    let mut prefix = vec![0u8; HELPER_VERSION.len() + 64];
    let read = file.read(&mut prefix).ok()?;
    String::from_utf8_lossy(&prefix[..read])
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with(HELPER_MARKER))
        .map(str::to_owned)
}

pub(crate) fn helper_installed(root: &Path) -> bool {
    installed_helper_version(root).is_some_and(|line| line == HELPER_VERSION)
}

/// An older OFA helper is installed, whose remembered rule may still let
/// every helper call through without a password; the next cleanup must
/// reinstall it with the current, narrower rule.
pub(crate) fn stale_helper_installed(root: &Path) -> bool {
    installed_helper_version(root).is_some_and(|line| line != HELPER_VERSION)
}

pub(crate) fn is_installed(root: &Path) -> bool {
    helper_installed(root)
        && under(root, POLICY_PATH).is_file()
        && under(root, RULES_PATH).is_file()
}

pub(crate) fn current_username() -> Option<String> {
    std::env::var("USER")
        .ok()
        .filter(|user| valid_username(user))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) struct PolkitStage {
    pub(crate) helper_path: String,
    pub(crate) policy_path: String,
    pub(crate) rules_path: String,
    _dir: tempfile::TempDir,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn stage_files() -> io::Result<PolkitStage> {
    let dir = tempfile::Builder::new().prefix("ofa-polkit-").tempdir()?;
    let helper_file = dir.path().join("ofa-cleanup-helper");
    let policy_file = dir
        .path()
        .join("io.github.thangvofastboy.ofa.cleanup.policy");
    fs::write(&helper_file, helper_script())?;
    fs::write(&policy_file, policy_xml())?;
    let rules_path = if let Some(user) = current_username()
        && let Some(rules) = rules_js(&user)
    {
        let file = dir.path().join("50-ofa-cleanup.rules");
        fs::write(&file, rules)?;
        file.display().to_string()
    } else {
        String::new()
    };
    Ok(PolkitStage {
        helper_path: helper_file.display().to_string(),
        policy_path: policy_file.display().to_string(),
        rules_path,
        _dir: dir,
    })
}

pub(crate) fn polkit_active() -> bool {
    #[cfg(all(target_os = "linux", not(test)))]
    {
        is_installed(Path::new("/"))
    }
    #[cfg(not(all(target_os = "linux", not(test))))]
    {
        false
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RevokeError {
    // keep-sorted start
    #[error("pkexec exited with {code:?}")]
    Exit { code: Option<i32> },
    #[error("authorization was cancelled")]
    NotAuthorized,
    #[error("could not remove the OFA Polkit policy")]
    Run(#[source] crate::process::Error),
    #[cfg(not(target_os = "linux"))]
    #[error("only available on Linux")]
    Unsupported,
    // keep-sorted end
}

/// Removes the installed helper, policy, and rule using `pkexec`. Blocking; call off UI thread.
#[cfg(target_os = "linux")]
pub(crate) fn revoke() -> Result<(), RevokeError> {
    revoke_with(Path::new("/"))
}

#[cfg(target_os = "linux")]
pub(crate) fn revoke_with(root: &Path) -> Result<(), RevokeError> {
    use super::system::{PKEXEC, command};
    let mut cmd = command(root, PKEXEC);
    cmd.args(["--disable-internal-agent", "/bin/sh", "-c", revoke_script()]);
    let ran = crate::process::run_unpiped(
        cmd,
        std::time::Duration::from_secs(60),
        4096,
        crate::process::end,
    )
    .map_err(|err| match err {
        crate::process::Error::TimedOut => RevokeError::NotAuthorized,
        other => RevokeError::Run(other),
    })?;
    match ran.status.code() {
        Some(0) => Ok(()),
        Some(126 | 127) => Err(RevokeError::NotAuthorized),
        code => Err(RevokeError::Exit { code }),
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn revoke() -> Result<(), RevokeError> {
    Err(RevokeError::Unsupported)
}
