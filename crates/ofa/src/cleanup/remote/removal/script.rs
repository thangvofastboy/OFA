//! The removal script an SSH device runs after the `Host` prelude
//! (`set -eu`). It reads and checks its whole request from stdin before it
//! deletes anything, then removes the items in order, each framed `S n`
//! then one `E n <word> <KiB>`. A dev tool cache is deleted only at the path
//! the script derives itself from the row and the device's environment; the
//! path, dev and inode the scan sent are only compared with it. Every check
//! runs again right before `rm`, and `rm` runs from the verified parent, so
//! a folder swapped above it cannot redirect it. `rm`, `stat`, `ps`, `id`
//! `df`, `awk` and `grep` come from `/usr/bin` or `/bin`, never from `PATH`. It never runs
//! as root. A record it cannot write ends it, and so does a heartbeat while
//! `rm` runs, so a cancel or a connection the device sees close stops it
//! before the next item; a link that dies silently stops it only once a
//! write fails.
use super::super::{
    docker,
    script::{CHECKS, DEVICE_ID, HEARTBEAT, ID_FILES, SELF_MARK, row_args},
    table::Row,
};
use std::fmt::Write as _;

/// The programs the removal trusts, found only in the system folders, and
/// the mount table it reads. Tests replace this fragment.
pub(in crate::cleanup::remote) const TOOLS: &str = r#"mountinfo=/proc/self/mountinfo
rm_budget=1800
tool_path() {
  for _dir in /usr/bin /bin; do
    [ -x "$_dir/$1" ] && [ ! -d "$_dir/$1" ] && { printf '%s' "$_dir/$1"; return 0; }
  done
  return 1
}
tools_ok=1
# Only GNU rm is known to keep --one-file-system; uutils accepts it and
# ignores it. Ubuntu keeps GNU rm as gnurm when rm is diverted to uutils.
rm_candidates='/usr/bin/rm /bin/rm /usr/bin/gnurm'
rm_cmd=
for _rm in $rm_candidates; do
  [ -x "$_rm" ] && [ ! -d "$_rm" ] || continue
  _version=$(with_budget 30 "$_rm" --version 2>/dev/null) || _version=
  case $_version in *'GNU coreutils'*) rm_cmd=$_rm; break ;; esac
done
[ -n "$rm_cmd" ] || tools_ok=0
stat_cmd=$(tool_path stat) || tools_ok=0
ps_cmd=$(tool_path ps) || tools_ok=0
id_cmd=$(tool_path id) || tools_ok=0
df_cmd=$(tool_path df) || tools_ok=0
awk_cmd=$(tool_path awk) || tools_ok=0
grep_cmd=$(tool_path grep) || tools_ok=0
"#;

/// The gates: Linux, the trusted tools, not root, a home folder. The
/// checks shared with the scan call `awk` and `grep`; these functions make
/// them the trusted ones.
const GATES: &str = r#"trap 'exit 141' PIPE
awk() { "$awk_cmd" "$@"; }
grep() { "$grep_cmd" "$@"; }
uname_s=$(uname -s 2>/dev/null) || uname_s=
emit U "$uname_s"
[ "$uname_s" = Linux ] || exit 0
[ "$tools_ok" = 1 ] || { emit W tools; exit 0; }
uid=$("$id_cmd" -u 2>/dev/null) || uid=
case $uid in '' | *[!0-9]* | 0) emit W root; exit 0 ;; esac
gid=$("$id_cmd" -g 2>/dev/null) || gid=
# Unknown, no group counts as the user's own.
case $gid in '' | *[!0-9]*) gid=none ;; esac
# An rm without --one-file-system (BusyBox) would fail every item; say so
# once. Nothing can exist under /proc/self to be removed.
with_budget 30 "$rm_cmd" -rf --one-file-system -- "/proc/self/.ofa-probe-$$" >/dev/null 2>&1 || { emit W tools; exit 0; }
case ${HOME:-} in /*) ;; *) emit W input; exit 0 ;; esac
home=$(cd -P -- "$HOME" 2>/dev/null && pwd -P) || { emit W input; exit 0; }
"#;

/// The request, read whole and checked line by line: any line it does not
/// expect, or a request without its closing `Z`, refuses the whole batch
/// before anything is deleted.
const READER: &str = r#"refuse_input() { emit W input; exit 0; }
digits() { case $1 in '' | *[!0-9]*) return 1 ;; esac; [ ${#1} -le 19 ]; }
plain_path() {
  case $1 in /*) ;; *) return 1 ;; esac
  case $1 in *[[:cntrl:]]* | *\\*) return 1 ;; esac
  return 0
}
# 0 when the item line in "$@" is whole and numbered after the last one.
check_item() {
  [ $# -ge 2 ] || return 1
  digits "$2" || return 1
  [ -z "$last" ] || [ "$2" -gt "$last" ] || return 1
  case $1 in
    D) [ $# -eq 7 ] && digits "$3" && row_spec "$3" && digits "$4" && digits "$5" && digits "$6" && plain_path "$7" ;;
    M) [ $# -eq 4 ] && digits "$3" && case $4 in sha256:*) ;; *) false ;; esac ;;
    C) [ $# -eq 3 ] && digits "$3" ;;
    *) false ;;
  esac
}
open=
pin_host=
pin_daemon=
want_id=
items=
count=0
last=
ended=0
while IFS= read -r line; do
  [ "$ended" = 0 ] || refuse_input
  case $line in
    Z) ended=1 ;;
    'O '*)
      [ -z "$items" ] || refuse_input
      plain_path "${line#O }" || refuse_input
      open="$open${line#O }
"
      ;;
    'P '*)
      [ -z "$items" ] && [ -z "$pin_host" ] || refuse_input
      set -f
      # shellcheck disable=SC2086
      set -- ${line#P }
      set +f
      [ $# -eq 2 ] || refuse_input
      case $1$2 in *[!A-Za-z0-9/._:-]*) refuse_input ;; esac
      pin_host=$1
      pin_daemon=$2
      ;;
    'N '*)
      [ -z "$want_id" ] || refuse_input
      valid_device_id "${line#N }" || refuse_input
      want_id=${line#N }
      ;;
    'D '* | 'M '* | 'C '*)
      case $line in *[[:cntrl:]]* | *\\*) refuse_input ;; esac
      set -f
      # shellcheck disable=SC2086
      set -- $line
      set +f
      check_item "$@" || refuse_input
      count=$((count + 1))
      [ "$count" -le 256 ] || refuse_input
      last=$2
      items="$items$line
"
      ;;
    *) refuse_input ;;
  esac
done
[ "$ended" = 1 ] || refuse_input
[ -n "$want_id" ] || refuse_input
# The device the scan ran on, and no other: a host name now pointing
# elsewhere, or a reinstalled device, removes nothing.
read_device_id
[ -n "$device_id" ] && [ "$device_id" = "$want_id" ] || { emit W device; exit 0; }
"#;

/// One dev tool cache: every check again, then `rm` from its verified
/// parent. Runs with errexit off (`|| :`); every way out prints its `E`.
const REMOVE_DEV: &str = r#"refresh_ps() {
  ps_ok=1
  ps_args=
  ps_comm=$(with_budget 60 "$ps_cmd" -eo comm= 2>/dev/null) || ps_ok=0
  [ -n "$ps_comm" ] || ps_ok=0
  if [ "$ps_ok" = 1 ]; then
    ps_args=$(with_budget 60 "$ps_cmd" -eo args= 2>/dev/null) || ps_ok=0
    [ -n "$ps_args" ] || ps_ok=0
  fi
}
remove_dev() {
  n=$1 sdev=$3 sino=$4 kib=$5 sent=$6
  row_spec "$2" || { emit E "$n" failed 0; return 0; }
  case $base in /*) ;; *) emit E "$n" moved 0; return 0 ;; esac
  if [ -n "$suffix" ]; then path=$base/$suffix; else path=$base; fi
  [ -e "$path" ] || [ -L "$path" ] || { emit E "$n" gone 0; return 0; }
  [ ! -L "$path" ] || { emit E "$n" link 0; return 0; }
  [ -d "$path" ] || { emit E "$n" replaced 0; return 0; }
  rb=$(cd -P -- "$base" 2>/dev/null && pwd -P) || { emit E "$n" failed 0; return 0; }
  r=$(cd -P -- "$path" 2>/dev/null && pwd -P) || { emit E "$n" failed 0; return 0; }
  if [ -n "$suffix" ]; then want=$rb/$suffix; else want=$rb; fi
  [ "$r" = "$want" ] || { emit E "$n" link 0; return 0; }
  case $r in *[[:cntrl:]]* | *' '* | *\\*) emit E "$n" name 0; return 0 ;; esac
  [ "$r" = "$sent" ] || { emit E "$n" moved 0; return 0; }
  case "$home/" in "${r%/}"/*) emit E "$n" home 0; return 0 ;; esac
  [ -O "$r" ] || { emit E "$n" owner 0; return 0; }
  mounted "$r"
  case $? in 0) emit E "$n" mount 0; return 0 ;; 1) ;; *) emit E "$n" failed 0; return 0 ;; esac
  has_markers "$mkind" "$markers" "$r" || { emit E "$n" marker 0; return 0; }
  refresh_ps
  if running_now "$running"; then emit E "$n" in_use 0; return 0; fi
  if is_open "$r"; then emit E "$n" open 0; return 0; fi
  parent=${r%/*} name=${r##*/}
  [ -n "$parent" ] && [ -n "$name" ] || { emit E "$n" failed 0; return 0; }
  rc=0
  (
    cd -P -- "$parent" 2>/dev/null || exit 4
    [ "$(pwd -P)" = "$parent" ] || exit 3
    # Someone else who can write the folder rm runs in could swap the
    # cache under it: anyone, or a group other than the user's own (a
    # umask of 002 makes that one writable everywhere), unless the sticky
    # bit is set. Checked on `.`, the folder now pinned, not on the path.
    pmode=$("$stat_cmd" -c '%u %g %a' -- . 2>/dev/null) || exit 4
    set -f
    # shellcheck disable=SC2086
    set -- $pmode
    set +f
    [ $# -eq 3 ] && digits "$1" && digits "$2" && digits "$3" || exit 4
    [ "$1" = "$uid" ] || exit 6
    if [ $((0$3 & 01000)) -eq 0 ]; then
      [ $((0$3 & 02)) -eq 0 ] || exit 7
      [ $((0$3 & 020)) -eq 0 ] || [ "$2" = "$gid" ] || exit 7
    fi
    [ -d "./$name" ] && [ ! -L "./$name" ] || exit 3
    now=$("$stat_cmd" -c '%d %i' -- "./$name" 2>/dev/null) || exit 4
    [ "$now" = "$sdev $sino" ] || exit 3
    emit X "$n"
    with_budget "$rm_budget" "$rm_cmd" -rf --one-file-system -- "./$name" >/dev/null 2>&1 || exit 5
  ) || rc=$?
  # Anything else, a signal during rm included, may have removed part.
  case $rc in
    0) emit E "$n" done "$kib" ;;
    3) emit E "$n" replaced 0 ;;
    4 | 141) emit E "$n" failed 0 ;;
    6) emit E "$n" owner 0 ;;
    7) emit E "$n" writable 0 ;;
    *) emit E "$n" partly 0 ;;
  esac
}
"#;

/// The items in order, Docker's pinned right before the first of them,
/// then the free space left.
const BATCH: &str = r#"docker_tried=0
while IFS= read -r line; do
  [ -n "$line" ] || continue
  set -f
  # shellcheck disable=SC2086
  set -- $line
  set +f
  emit S "$2"
  case $1 in
    D) remove_dev "$2" "$3" "$4" "$5" "$6" "$7" </dev/null || : ;;
    M | C)
      if [ "$docker_tried" = 0 ]; then
        docker_tried=1
        if [ -n "$pin_host" ]; then docker_pinned "$pin_host" "$pin_daemon" </dev/null || :; fi
      fi
      if [ "$1" = M ]; then
        remove_image "$2" "$4" "$3" </dev/null || :
      else
        prune_build_cache "$2" "$3" </dev/null || :
      fi
      ;;
  esac
done <<ITEMS
$items
ITEMS
free=$(with_budget 60 "$df_cmd" -Pk -- "$home" 2>/dev/null | awk 'NR == 2 { print $4 }') || free=
case $free in '' | *[!0-9]*) ;; *) emit F "$free" ;; esac
"#;

/// The removal script, heartbeats every `heartbeat_secs`: the table of
/// `rows` it derives every path from, the checks shared with the scan, and
/// Docker's functions.
pub(in crate::cleanup::remote) fn removal_body(rows: &[Row], heartbeat_secs: u32) -> String {
    let mut table = String::from("row_spec() {\n  case $1 in\n");
    for (index, row) in rows.iter().enumerate() {
        let Some(args) = row_args(row) else {
            continue;
        };
        let _ = writeln!(table, "    {index}) set_row {args} ;;");
    }
    table.push_str("    *) return 1 ;;\n  esac\n}\n");
    format!(
        "{SELF_MARK}heartbeat={heartbeat_secs}\n{HEARTBEAT}{TOOLS}{GATES}set_row() {{ base=$1 suffix=$2 mkind=$3 markers=$4 running=$5; }}\n{CHECKS}{table}{ID_FILES}{DEVICE_ID}{READER}{REMOVE_DEV}{}{}{BATCH}",
        docker::ENDPOINT,
        docker::REMOVE,
    )
}
