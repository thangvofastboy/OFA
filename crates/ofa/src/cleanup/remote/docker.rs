//! Docker on an SSH device: its own daemon's dangling images and build
//! cache, never its volumes, containers or networks, and never as root.
//! The scan pins the daemon (endpoint and daemon id) and the images by id;
//! the removal acts only while the same daemon answers on the same
//! endpoint, only on the ids it is given, only while each is still
//! untagged, with `docker image rm` without force so Docker itself refuses
//! an image a container uses, and prunes the build cache without `--all`,
//! as this machine's clean up does (`cleanup/remove/local.rs`).
use super::{Item, parse::Error};
use std::collections::HashSet;

/// The most dangling images one scan offers.
pub(super) const MAX_REMOTE_IMAGES: usize = 200;
/// The longest daemon id accepted; Docker's are about 40 characters.
const MAX_DAEMON_ID: usize = 128;
/// The longest build cache size text accepted, such as `2.5GB (100%)`.
const MAX_SIZE_TEXT: usize = 64;

/// The daemon a scan found its Docker items on: what removal must still
/// find there before it touches any of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DockerPin {
    /// `docker info`'s `ID`.
    pub(crate) daemon: String,
    /// The endpoint, `unix://` and the path of the system or rootless socket.
    pub(crate) host: String,
}

/// Why a scan has no Docker part although `docker` is installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DockerSkipped {
    /// Its endpoint or daemon did not answer.
    Down,
    /// Its endpoint is not this device's own socket, so its daemon may be
    /// another machine's.
    Elsewhere,
}

impl DockerSkipped {
    pub(super) fn parse(word: &str) -> Option<Self> {
        match word {
            "docker_down" => Some(Self::Down),
            "docker_elsewhere" => Some(Self::Elsewhere),
            _ => None,
        }
    }
}

/// The Docker records of one scan, in the order the script prints them.
#[derive(Debug, Default)]
pub(super) struct Records {
    build_cache_seen: bool,
    images: HashSet<String>,
    pub(super) pin: Option<DockerPin>,
    pub(super) skipped: Option<DockerSkipped>,
}

impl Records {
    /// Whether a Docker record came, after which no row may.
    pub(super) fn started(&self) -> bool {
        self.pin.is_some() || self.skipped.is_some()
    }

    /// Takes `P <host> <daemon>`.
    pub(super) fn pin(&mut self, host: &str, daemon: &str) -> Result<(), Error> {
        if self.started() {
            return Err(Error::Unexpected('P'));
        }
        if !local_socket(host) || !daemon_id(daemon) {
            return Err(Error::BadDockerPin);
        }
        self.pin = Some(DockerPin {
            daemon: daemon.to_owned(),
            host: host.to_owned(),
        });
        Ok(())
    }

    /// Takes `W docker_down` or `W docker_elsewhere`.
    pub(super) fn skip(&mut self, skipped: DockerSkipped) -> Result<(), Error> {
        if self.started() {
            return Err(Error::Unexpected('W'));
        }
        self.skipped = Some(skipped);
        Ok(())
    }

    /// Takes `I <image id> <bytes>`.
    pub(super) fn image(&mut self, id: &str, bytes: u64) -> Result<Item, Error> {
        if self.pin.is_none() || self.build_cache_seen {
            return Err(Error::Unexpected('I'));
        }
        if !image_id(id) {
            return Err(Error::BadImageId);
        }
        if self.images.len() >= MAX_REMOTE_IMAGES {
            return Err(Error::TooManyImages);
        }
        if !self.images.insert(id.to_owned()) {
            return Err(Error::DuplicateImage);
        }
        Ok(Item::Image {
            id: id.to_owned(),
            kib: bytes.div_ceil(1024),
        })
    }

    /// Takes `B <reclaimable>`, Docker's own size text. One that frees
    /// nothing or does not read is not offered, as on this machine.
    pub(super) fn build_cache(&mut self, text: &str) -> Result<Option<Item>, Error> {
        if self.pin.is_none() || self.build_cache_seen {
            return Err(Error::Unexpected('B'));
        }
        if text.len() > MAX_SIZE_TEXT {
            return Err(Error::FieldTooLong);
        }
        self.build_cache_seen = true;
        Ok(crate::cleanup::docker::parse_size(text)
            .filter(|bytes| *bytes > 0)
            .map(|bytes| Item::BuildCache {
                kib: bytes.div_ceil(1024),
            }))
    }
}

/// `sha256:` and 64 lowercase hex digits, as `image ls --no-trunc` prints.
pub(super) fn image_id(id: &str) -> bool {
    id.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// A plain id: letters, digits, `:`, `_` and `-`, not starting with `-`.
fn daemon_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_DAEMON_ID
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'_' | b'-'))
}

/// `unix://` and an absolute path to a `docker.sock` of plain components.
/// The script decided it is the device's own socket; this only makes sure
/// the value is safe to send back as one word on a line.
fn local_socket(host: &str) -> bool {
    let Some(path) = host.strip_prefix("unix:///") else {
        return false;
    };
    let plain = path
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-'));
    // Split by hand: `Path::components` would drop a `.` or an empty part.
    plain
        && path.ends_with("/docker.sock")
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// How the script finds the device's Docker endpoint and decides it is its
/// own, ranked as `cleanup::docker::resolve` ranks them on this machine:
/// `DOCKER_HOST` when set, else the current context's. Only the system
/// socket or the rootless one in `$XDG_RUNTIME_DIR` counts, compared by
/// the folders they resolve to, and only while it is a socket, not a link
/// to one; anything else may be forwarded from another machine. Every
/// docker call runs under a budget (`docker_budget` seconds for a query,
/// `docker_change_budget` for a removal), so a hung daemon ends the call.
pub(super) const ENDPOINT: &str = r#"docker_budget=${docker_budget:-30}
docker_change_budget=${docker_change_budget:-900}
docker_query() { with_budget "$docker_budget" docker "$@"; }
docker_endpoint() {
  case ${DOCKER_HOST:-} in
    *[![:space:]]*) printf '%s' "$DOCKER_HOST"; return 0 ;;
  esac
  docker_query context inspect --format '{{.Endpoints.docker.Host}}' 2>/dev/null
}
docker_local() (
  case $1 in unix:///*) ;; *) exit 1 ;; esac
  sock=${1#unix://}
  # The parser takes only plain spellings, so refuse the others here.
  case $sock in *[!A-Za-z0-9/._-]* | *//* | */./* | */../*) exit 1 ;; */docker.sock) ;; *) exit 1 ;; esac
  [ -S "$sock" ] && [ ! -L "$sock" ] || exit 1
  dir=$(cd -P -- "${sock%/docker.sock}/" 2>/dev/null && pwd -P) || exit 1
  sys=$(cd -P -- /var/run 2>/dev/null && pwd -P) || sys=
  [ -n "$sys" ] && [ "$dir" = "$sys" ] && exit 0
  case ${XDG_RUNTIME_DIR:-} in /*) ;; *) exit 1 ;; esac
  run=$(cd -P -- "$XDG_RUNTIME_DIR" 2>/dev/null && pwd -P) || exit 1
  [ "$dir" = "$run" ]
)
"#;

/// The scan's Docker part, after the rows: `P`, then `I` per dangling
/// image up to `$image_cap`, then `B`; or one `W` saying why there is no
/// Docker part. A subshell, so its names cannot touch the rows' variables.
/// An empty endpoint is `docker_down` (nothing is configured to answer);
/// a rootless socket with no `XDG_RUNTIME_DIR` to prove it is
/// `docker_elsewhere`.
pub(super) const SCAN: &str = r#"docker_scan() (
  command -v docker >/dev/null 2>&1 || exit 0
  host=$(docker_endpoint) || host=
  [ -n "$host" ] || { emit W docker_down; exit 0; }
  docker_local "$host" || { emit W docker_elsewhere; exit 0; }
  id=$(docker_query --host "$host" info --format '{{.ID}}' 2>/dev/null) || id=
  case $id in '' | -* | *[!A-Za-z0-9:_-]*) emit W docker_down; exit 0 ;; esac
  [ ${#id} -le 128 ] || { emit W docker_down; exit 0; }
  emit P "$host" "$id"
  ids=$(docker_query --host "$host" image ls --quiet --no-trunc --filter dangling=true 2>/dev/null) || ids=
  found=0
  seen=
  printf '%s\n' "$ids" | while IFS= read -r image; do
    case $image in sha256:*) ;; *) continue ;; esac
    hex=${image#sha256:}
    case $hex in *[!0-9a-f]*) continue ;; esac
    [ ${#hex} -eq 64 ] || continue
    case " $seen " in *" $image "*) continue ;; esac
    seen="$seen $image"
    [ "$found" -lt "$image_cap" ] || break
    size=$(docker_query --host "$host" image inspect --format '{{.Size}}' -- "$image" 2>/dev/null) || continue
    case $size in '' | *[!0-9]*) continue ;; esac
    [ ${#size} -le 19 ] || continue
    emit I "$image" "$size"
    found=$((found + 1))
  done
  cache=$(docker_query --host "$host" system df --format '{{.Type}}|{{.Reclaimable}}' 2>/dev/null | awk -F '|' '$1 == "Build Cache" { print $2; exit }') || cache=
  case $cache in '' | *[[:cntrl:]]*) ;; *) if [ ${#cache} -le 64 ]; then emit B "$cache"; fi ;; esac
)
"#;

/// The removal's Docker functions, for the batch script (R2.T3), which
/// reads the pin and the items from stdin and frames each item's records.
/// The batch calls `docker_pinned host daemon` right before its Docker
/// items: it succeeds only while Docker still resolves to the device's own
/// `host` and its daemon is `daemon`, and then sets `pinned_host`, the only
/// endpoint the item functions use, and lists the dangling images once, as
/// this machine's clean up does. `remove_image n id kib` removes `id` only
/// while it is in that list and untagged, without force; `prune_build_cache
/// n kib` prunes without `--all` and with an empty `DOCKER_CONFIG`, so a
/// buildx `builder` alias cannot send it to another builder. Each prints
/// one `E` record: `done` with the KiB freed, or why not.
#[cfg_attr(not(test), expect(dead_code, reason = "wired in R2.T3"))]
pub(super) const REMOVE: &str = r#"pinned_host=
pinned_listed=0
pinned_dangling=
docker_pinned() {
  pinned_host=
  pinned_listed=0
  pinned_dangling=
  _host=$(docker_endpoint) || return 1
  [ -n "$_host" ] && [ "$_host" = "$1" ] || return 1
  docker_local "$_host" || return 1
  _id=$(docker_query --host "$_host" info --format '{{.ID}}' 2>/dev/null) || return 1
  [ -n "$2" ] && [ "$_id" = "$2" ] || return 1
  pinned_host=$_host
  if pinned_dangling=$(docker_query --host "$pinned_host" image ls --quiet --no-trunc --filter dangling=true 2>/dev/null); then
    pinned_listed=1
  else
    pinned_dangling=
  fi
  return 0
}
remove_image() {
  [ -n "$pinned_host" ] || { emit E "$1" endpoint 0; return 0; }
  case $2 in sha256:*) ;; *) emit E "$1" failed 0; return 0 ;; esac
  case ${2#sha256:} in *[!0-9a-f]*) emit E "$1" failed 0; return 0 ;; esac
  [ ${#2} -eq 71 ] || { emit E "$1" failed 0; return 0; }
  [ "$pinned_listed" = 1 ] || { emit E "$1" failed 0; return 0; }
  case "
$pinned_dangling
" in *"
$2
"*) ;; *) emit E "$1" changed 0; return 0 ;; esac
  if ! _tags=$(docker_query --host "$pinned_host" image inspect --format '{{len .RepoTags}}' -- "$2" 2>&1); then
    case $_tags in *"No such image"*) emit E "$1" gone 0 ;; *) emit E "$1" failed 0 ;; esac
    return 0
  fi
  # A warning on stderr may come first; the count is the last line.
  _tags=${_tags##*
}
  [ "$_tags" = 0 ] || { emit E "$1" changed 0; return 0; }
  if _err=$(with_budget "$docker_change_budget" docker --host "$pinned_host" image rm -- "$2" 2>&1 >/dev/null); then
    emit E "$1" done "$3"
    return 0
  fi
  case $_err in
    *[Cc]onflict*) emit E "$1" in_use 0 ;;
    *"No such image"*) emit E "$1" gone 0 ;;
    *) emit E "$1" failed 0 ;;
  esac
}
prune_build_cache() {
  [ -n "$pinned_host" ] || { emit E "$1" endpoint 0; return 0; }
  _cfg=$(command -p mktemp -d 2>/dev/null) || { emit E "$1" failed 0; return 0; }
  case $_cfg in /*) ;; *) emit E "$1" failed 0; return 0 ;; esac
  _rc=0
  _out=$(DOCKER_CONFIG=$_cfg; export DOCKER_CONFIG; with_budget "$docker_change_budget" docker --host "$pinned_host" builder prune -f 2>/dev/null) || _rc=$?
  command -p rm -rf -- "$_cfg" 2>/dev/null || :
  [ "$_rc" = 0 ] || { emit E "$1" failed 0; return 0; }
  # What Docker says it freed, in its decimal units; else the scan's count.
  _freed=$(printf '%s\n' "$_out" | awk '/^Total reclaimed space:/ {
    v = $4
    if (v !~ /^[0-9]+(\.[0-9]+)?(B|kB|KB|MB|GB|TB)$/) exit
    n = v; sub(/[A-Za-z]+$/, "", n)
    u = v; sub(/^[0-9.]+/, "", u)
    m = 1
    if (u == "kB" || u == "KB") m = 1e3; else if (u == "MB") m = 1e6; else if (u == "GB") m = 1e9; else if (u == "TB") m = 1e12
    printf "%.0f\n", int((n * m + 1023) / 1024)
    exit
  }') || _freed=
  case $_freed in '' | *[!0-9]*) _freed=$2 ;; esac
  emit E "$1" done "$_freed"
}
"#;
