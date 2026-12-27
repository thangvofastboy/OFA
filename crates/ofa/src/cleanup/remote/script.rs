//! The scan script an SSH device runs after the `Host` prelude (`set -eu`).
//! It only reads: `uname`, `df`, `ps`, `cd -P`/`pwd -P`, `stat`, `du`, the
//! mount table, and Docker's own listings (`docker.rs`). Its output is NUL-terminated fields, a one-letter tag
//! first, so no name the host holds can forge a record; its input, the open
//! pane folders, comes on stdin, never in the script text. Every slow
//! command runs under `with_heartbeat`, which prints `H` while it runs so
//! the idle limit only stops a host that stopped answering, and kills the
//! command when the channel closes.
use super::{
    docker,
    table::{Row, base_var},
};
use crate::cleanup::home::{Marker, Running};
use herdr_client::shell_quote;
use std::fmt::Write as _;

/// How often a slow command says it is still running.
pub(super) const HEARTBEAT_SECS: u32 = 2;
/// The first line of both scripts. The script reaches the device as a
/// shell's argument, so `ps` lists it, row programs and all; `running_now`
/// drops every listed line that holds this, so neither a script nor another
/// run of it counts as a program of a row.
pub(super) const SELF_MARK: &str = "self_mark=ofa-cleanup-script\n";

/// `emit`, `with_heartbeat`, and `with_budget seconds cmd...`, which also
/// stops `cmd` once it has run for about `seconds` (whole heartbeats), so a
/// hung program ends instead of keeping the run alive with heartbeats.
pub(super) const HEARTBEAT: &str = r#"exec 3>&1
emit() { for f do printf '%s\0' "$f" || exit 141; done; }
with_heartbeat() { with_budget 0 "$@"; }
with_budget() {
  _limit=$1
  shift
  "$@" &
  _cmd=$!
  (
    trap 'kill "$_cmd" 2>/dev/null; exit 141' PIPE
    _ticks=0
    while sleep "$heartbeat" 3>&-; do
      printf 'H\0' >&3 || { kill "$_cmd" 2>/dev/null; exit 141; }
      _ticks=$((_ticks + 1))
      if [ "$_limit" -gt 0 ] && [ $((_ticks * heartbeat)) -ge "$_limit" ]; then
        kill "$_cmd" 2>/dev/null
        exit 0
      fi
    done
  ) >/dev/null &
  _hb=$!
  _rc=0
  wait "$_cmd" || _rc=$?
  kill "$_hb" 2>/dev/null || :
  wait "$_hb" 2>/dev/null || :
  return "$_rc"
}
"#;

/// The files naming the device: its machine id, and this boot's id, which
/// tells apart cloned machines sharing a machine id. Tests replace this.
pub(super) const ID_FILES: &str =
    "machine_id_file=/etc/machine-id\nboot_id_file=/proc/sys/kernel/random/boot_id\n";

/// `read_device_id`, which sets `$device_id` to `machine:boot` when both
/// files hold a valid id, else to the one that does, else to nothing. An
/// id is 32 lowercase hex digits or a 36-character UUID; `valid_device_id`
/// takes what `read_device_id` can give. Only the shell reads, so no tool
/// is trusted for it.
pub(super) const DEVICE_ID: &str = r#"valid_id() {
  case ${#1} in
    32) case $1 in *[!0-9a-f]*) return 1 ;; esac ;;
    36) case $1 in *[!0-9a-f-]*) return 1 ;; esac ;;
    *) return 1 ;;
  esac
}
valid_device_id() {
  case $1 in
    *:*) valid_id "${1%%:*}" && valid_id "${1#*:}" ;;
    *) valid_id "$1" ;;
  esac
}
read_id_file() {
  _read_id=
  { IFS= read -r _read_id <"$1"; } 2>/dev/null || :
  valid_id "$_read_id" || _read_id=
}
read_device_id() {
  read_id_file "$machine_id_file"
  _machine=$_read_id
  read_id_file "$boot_id_file"
  if [ -n "$_machine" ] && [ -n "$_read_id" ]; then
    device_id=$_machine:$_read_id
  else
    device_id=$_machine$_read_id
  fi
}
"#;

/// The scan's prologue: the system gate, the device's id, free space, the
/// pane folders on stdin, and one `ps` listing.
const COMMON: &str = r#"mountinfo=/proc/self/mountinfo
uname_s=$(uname -s 2>/dev/null) || uname_s=
emit U "$uname_s"
[ "$uname_s" = Linux ] || exit 0
read_device_id
[ -z "$device_id" ] || emit N "$device_id"
case ${HOME:-} in /*) ;; *) exit 0 ;; esac
home=$(cd -P -- "$HOME" 2>/dev/null && pwd -P) || exit 0
free=$(with_heartbeat df -Pk -- "$home" 2>/dev/null | awk 'NR == 2 { print $4 }') || free=
case $free in '' | *[!0-9]*) ;; *) emit F "$free" ;; esac
open=
while IFS= read -r line; do
  case $line in 'O '*) open="$open${line#O }
" ;; esac
done
# A ps that fails or lists nothing (BusyBox has no -e) makes every row busy,
# and says so once.
ps_ok=1
ps_args=
ps_comm=$(with_heartbeat ps -eo comm= 2>/dev/null) || ps_ok=0
[ -n "$ps_comm" ] || ps_ok=0
if [ "$ps_ok" = 1 ]; then
  ps_args=$(with_heartbeat ps -eo args= 2>/dev/null) || ps_ok=0
  [ -n "$ps_args" ] || ps_ok=0
fi
[ "$ps_ok" = 1 ] || emit W ps
"#;

/// What both scripts check a dev tool cache with: the bases derived from
/// the host's own environment, the programs that use a row, its markers,
/// the open pane folders and the mount table. The caller fills `$open`,
/// `$ps_ok`, `$ps_comm`, `$ps_args` and `$mountinfo`.
pub(super) const CHECKS: &str = r#"abs() { case ${1:-} in /*) printf '%s' "$1" ;; *) printf '%s' "$2" ;; esac; }
cache=$(abs "${XDG_CACHE_HOME:-}" "$HOME/.cache")
cargo=$(abs "${CARGO_HOME:-}" "$HOME/.cargo")
go=$(abs "${GOCACHE:-}" "$cache/go-build")
gradle=$(abs "${GRADLE_USER_HOME:-}" "$HOME/.gradle")
npm=$(abs "${npm_config_cache:-}" "$(abs "${NPM_CONFIG_CACHE:-}" "$HOME/.npm")")
pip=$(abs "${PIP_CACHE_DIR:-}" "$cache/pip")
# A program of the row runs now; when ps failed, every row counts as busy.
running_now() {
  [ "$ps_ok" = 1 ] || return 0
  _others=$(printf '%s\n' "$ps_args" | grep -Fv -- "$self_mark") || _others=
  for spec in $1; do
    case $spec in
      p:*)
        want=${spec#p:}
        printf '%s\n' "$ps_comm" | grep -Fqx -- "$want" && return 0
        printf '%s\n' "$_others" | awk -v w="$want" '{ for (i = 1; i <= NF; i++) { n = $i; sub(/.*\//, "", n); if (n == w) { f = 1; exit } } } END { exit !f }' && return 0
        ;;
      c:*)
        printf '%s\n' "$_others" | grep -Fq -- "${spec#c:}" && return 0
        ;;
    esac
  done
  return 1
}
has_markers() {
  case $1 in
    none) return 0 ;;
    all) for m in $2; do [ -e "$3/$m" ] || return 1; done; return 0 ;;
    any) for m in $2; do [ -e "$3/$m" ] && return 0; done; return 1 ;;
  esac
  return 1
}
# 0 when a pane's folder is $1 or below it.
# A subshell of its own, so its names cannot touch the caller's $r.
is_open() (
  printf '%s' "$open" | {
    while IFS= read -r pane; do
      [ -n "$pane" ] || continue
      real=$(cd -P -- "$pane" 2>/dev/null && pwd -P) || real=$pane
      case "$real/" in "$1"/*) exit 0 ;; esac
    done
    exit 1
  }
)
# 0 when $1 is a mount point or holds one, 1 when not, else unknown.
mounted() {
  [ -r "$mountinfo" ] || return 2
  awk -v p="$1" '$5 == p || index($5, p "/") == 1 { f = 1 } END { exit !f }' "$mountinfo"
}
"#;

/// One row of the scan.
const SCAN_ROW: &str = r#"# Runs with errexit off (`|| :`): every check reports its own refusal.
scan_row() {
  n=$1 base=$2 suffix=$3 mkind=$4 markers=$5 running=$6
  case $base in /*) ;; *) return 0 ;; esac
  if [ -n "$suffix" ]; then path=$base/$suffix; else path=$base; fi
  [ -e "$path" ] || [ -L "$path" ] || return 0
  emit S "$n"
  if [ -L "$path" ] || [ ! -d "$path" ]; then emit E "$n" symlink; return 0; fi
  rb=$(cd -P -- "$base" 2>/dev/null && pwd -P) || { emit E "$n" failed; return 0; }
  r=$(cd -P -- "$path" 2>/dev/null && pwd -P) || { emit E "$n" failed; return 0; }
  if [ -n "$suffix" ]; then want=$rb/$suffix; else want=$rb; fi
  [ "$r" = "$want" ] || { emit E "$n" symlink; return 0; }
  case $r in *[[:cntrl:]]* | *' '* | *\\*) emit E "$n" name; return 0 ;; esac
  case "$home/" in "${r%/}"/*) emit E "$n" home; return 0 ;; esac
  [ -O "$r" ] || { emit E "$n" owner; return 0; }
  mounted "$r"
  case $? in 0) emit E "$n" mount; return 0 ;; 1) ;; *) emit E "$n" failed; return 0 ;; esac
  has_markers "$mkind" "$markers" "$r" || { emit E "$n" marker; return 0; }
  if is_open "$r"; then emit E "$n" open; return 0; fi
  id=$(stat -c '%d %i' -- "$r" 2>/dev/null) || { emit E "$n" failed; return 0; }
  dev=${id%% *} ino=${id##* }
  case $dev$ino in '' | *[!0-9]*) emit E "$n" failed; return 0 ;; esac
  out=$(with_heartbeat du -sk -- "$r" 2>/dev/null) || { emit E "$n" failed; return 0; }
  kib=${out%%[!0-9]*}
  [ -n "$kib" ] || { emit E "$n" failed; return 0; }
  busy=0
  if running_now "$running"; then busy=1; fi
  emit R "$n" "$r" "$dev" "$ino" "$kib" "$busy"
}
"#;

/// What the script needs of `row`: its base variable, quoted suffix, marker
/// kind, quoted markers and quoted programs. `None` for a row whose base
/// the script cannot derive.
pub(super) fn row_args(row: &Row) -> Option<String> {
    let base = base_var(row.base)?;
    let (kind, markers) = match row.marker {
        Marker::All(names) => ("all", names.join(" ")),
        Marker::Any(names) => ("any", names.join(" ")),
        Marker::None => ("none", String::new()),
    };
    let running = row
        .running
        .iter()
        .map(|running| match running {
            Running::Contains(word) => format!("c:{word}"),
            Running::Program(word) => format!("p:{word}"),
        })
        .collect::<Vec<_>>()
        .join(" ");
    Some(format!(
        "\"${base}\" {} {kind} {} {}",
        shell_quote(row.suffix),
        shell_quote(&markers),
        shell_quote(&running),
    ))
}

/// The scan script for `rows`, heartbeats every `heartbeat_secs`.
pub(super) fn scan_body(rows: &[Row], heartbeat_secs: u32) -> String {
    let mut body = format!(
        "{SELF_MARK}heartbeat={heartbeat_secs}\nimage_cap={}\n{HEARTBEAT}{ID_FILES}{DEVICE_ID}{COMMON}{CHECKS}{SCAN_ROW}",
        docker::MAX_REMOTE_IMAGES
    );
    for (index, row) in rows.iter().enumerate() {
        let Some(args) = row_args(row) else {
            continue;
        };
        let _ = writeln!(body, "scan_row {index} {args} || :");
    }
    body.push_str(docker::ENDPOINT);
    body.push_str(docker::SCAN);
    body.push_str("docker_scan || :\n");
    body
}
