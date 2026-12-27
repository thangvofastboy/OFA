Status: plan reviewed 2026-12-26
Path: full (serious: deletes user data on another machine)
Used by: docs/plans/2026-12-25-auto-cleanup.md (its SSH phase runs on this plan's v1)

# Clean up on the selected SSH device (v1: fixed tool-cache table and Docker leftovers)

## Why it does not work today

Deliberate limit: `scan_cleanup` (`window/cleanup_drawer.rs:262-273`) opens the drawer in
`Failure::NotLocal` ("Clean up scans this machine. Switch to its local session.") unless
`pr_origin()` (`menu/pr.rs:15-21`) is `Origin::Local`. Removal refuses the same way
(`window/cleanup_drawer/removal.rs:209-219`, `window/cleanup_drawer/phone.rs:378-384`). The whole
module is local: `home/dirs.rs` reads this process's environment, `std::fs`, local `git`, `/proc`,
`/proc/self/mountinfo`, `Snapshot::start()` disk figures, local polkit, local `DOCKER_HOST`
(`cleanup/docker.rs`). The phone API (`remote/cleanup.rs`) drives the same drawer, so it inherits
the refusal.

## Goal and v1 scope

When the selected endpoint is a saved SSH device on a Linux host, Scan and Clean run on that
host for a small, fixed set of items, with the same drawer, ticks, confirm dialog and report. The
dialog names the host ("Delete N items on X").

In v1, user-level only, no root:
- **Dev tool caches**: the rows of the first `HOME_GROUPS` group (`cleanup/home/table.rs:193-311`)
  that start ticked: cargo registry cache, cargo registry sources, cargo git checkouts, npm
  `_cacache`, yarn, pip, gradle `caches`, go build cache, pnpm metadata, uv, poetry cache, poetry
  artifacts, composer. The remote table is generated from those `Source` values (base, `Find`,
  `Marker`, `Running`), filtered by `ticked`, so the list is declared once. Rows that start
  unticked (Rust toolchain, maven, pnpm store, ccache, sccache, Playwright, Cypress) are not in v1.
- **Docker** through the host's own `docker` CLI: dangling images and the build cache.

Deferred to the peer/headless OFA (dispatch rows 8/9, `docs/plans/2026-12-25-peer-pc-and-headless.md`),
which would run the existing Rust checks on the host instead of re-implementing them in shell:
merged-PR worktrees (they must go through that host's Herdr daemon, not `git worktree remove`
over SSH), project build artifacts (they need `git check-ignore`/`ls-files` and the marker walk of
`cleanup/caches.rs`), logs, Trash, old temp files, app and IDE caches, snap leftovers, stopped
containers, volumes, running containers, and every root group (no `sudo` over SSH at all). The
drawer shows one line for them: "Not available on SSH devices yet: worktrees, project build
caches, logs, Trash, temp files, app and IDE caches, system items."

Hosts: Linux only in v1. The scan's first record is `uname -s`; any other answer fails with
"Clean up on SSH devices supports Linux hosts for now." Forms are POSIX where that costs nothing
(`du -sk`, `df -Pk`, `cd -P`/`pwd -P`); `stat -c` and `/proc/self/mountinfo` are Linux-only and are
the reason for the limit. WSL and socket endpoints keep `NotLocal`, with wording that says so.

## Decisions carried from review 1

- **Target type**: reuse `pull_request::Origin::{Local, Ssh(String)}` (`pull_request/model.rs:15-21`),
  which `pr_origin()` already returns, plus the pinned endpoint. No new `Place` or `Target` enum
  for the location (AGENTS.md forbids mirror enums; `cleanup::Target` already exists at
  `cleanup/remove.rs:108`).
- **Pin**: a scan records `RunPin { endpoint_id: String, origin: Origin, boot_id }`, defined once
  in `cleanup/pin.rs` and shared with the auto-cleanup plan (whichever lands first adds it). `Endpoint.id`
  (`endpoint.rs:136-137`) is the stable key; every guard resolves it with
  `endpoints.iter().position(|e| e.id == pin.endpoint_id)` and reads that index through
  `endpoint_snapshot(index)` (`dispatch/hosts.rs:46-57`, which takes an index, not an id). The
  removal refuses when the endpoint is gone, its target is no longer `pin.origin`, it is not
  connected (its open pane cwds cannot be known then), or the snapshot's `boot_id` changed (that
  device's Herdr restarted, so its panes may have moved: "Scan again").
- **Transport**: `teleport::Host::new(&ConnectTarget)` and its private `Host::stream`
  (`teleport/host.rs:129-144`, "`Host::run` without Teleport's step context"), made `pub(crate)`.
  It is the only `Host` call that takes both stdin and caller-chosen `ScriptLimits`;
  `capture_bounded` hard-codes empty input (`:181-190`) and `run`/`query` need a teleport `Step`.
- **Item identity**: a new `cleanup::Target::Remote(remote::Item)` variant, with
  `remote::Item::{DevCache { row, path, file: FileId, kib }, Image { id, kib }, BuildCache { kib }}`.
  `cleanup::remove` dispatches on the scan's `Origin`: the local remover refuses `Target::Remote`
  and the remote remover refuses every other variant, so a remote path can never reach `std::fs`
  and a local item can never reach the host.
- **Ripple of the new variant** (every exhaustive match gets an arm, so the compiler lists them):
  `is_safe_auto` (`cleanup/ai_pick.rs:45-60`) returns true for `DevCache` rows not `busy` and for
  `Image`/`BuildCache`, so the drawer's AI pick works over remote items like local ones;
  `FreedGroup::of` (`cleanup/report.rs`) maps `DevCache` to `DevCaches` and the Docker items to
  `Docker`; `rows.rs` labels and reasons; `pick.rs` `ticked_by_default` (ticked unless `busy`) and
  `ai_candidates`; `cleanup::overview` open rule (false: the script never offers a row that is
  open). The phone's listing shows remote items read-only (its `remove` is refused, below).

## Remote script contract

Both scripts run after the `Host` prelude, which starts with `set -eu` (`teleport/host.rs:107`).

**Output** is NUL-delimited records, each starting with a one-letter tag, with a fixed field count
per tag. The parser (`cleanup/remote/parse.rs`) is a bounded `Write` sink that rejects: an unknown
tag, a wrong field count, a control byte inside a field, non-UTF-8 (refused, never converted
lossily), a row or item number the request did not name, a relative path, an image id that is not
`sha256:` plus 64 hex digits, and output past the byte limit. A rejected record fails the whole
scan or batch; nothing is guessed.

**Input** goes on stdin, never in the script text (which travels inside the ssh argv,
`herdr-client/src/script.rs:63`). It is newline-delimited and read with `IFS= read -r line` (one
record per line, fields split by the script on the first spaces, the path last so it may hold
spaces), because every value Rust sends was
checked first to hold no control byte: an item path with one is never offered, and an open pane
cwd with one makes the whole run refuse ("A pane's folder name cannot be checked safely"). `/bin/sh`
`read` cannot split NUL input under dash, which is why the two directions differ: output records
and their fields are NUL-separated, input records are lines.

**Guards under `set -eu`**: each item runs as `item "$n" ... || rc=$?`, so errexit is off inside the
function and one failing `du`, `stat` or `rm` is reported for that item only. Rule: every check
and every command inside `item` ends in `|| { emit E "$n" <reason>; return 0; }`, so a failure is
always reported as that item's `E` record and never falls through to the next check or aborts the
batch. Every path is passed after `--`.

**Heartbeats and idle**: one wrapper, `with_heartbeat cmd args...`, runs every command that can
be slow (`du`, `rm`, `ps`, `docker info`, `docker context inspect`, `docker image ls`,
`docker image inspect`, `docker image rm`, `docker builder prune`, `docker system df`) in the
background of the script; it prints `H` every 2 s while the command runs and returns its status
from `wait`. No slow command runs outside it. The caller sets `ScriptLimits { idle: 20 s }`
explicitly (the default `QUERY_IDLE` is 60 s, `teleport/host.rs:15`) and a bounded output limit.

**Cancel**: killing the local ssh does not signal the remote shell (`-T`, no pty,
`herdr-client/src/ssh.rs:455-489`); the comment at `script.rs:39-40` is too optimistic for a long
`rm`. So the script traps `PIPE HUP TERM` to kill the background `du`/`rm` and exit, and the next
heartbeat after the channel closes raises `SIGPIPE`. Because a `SIGPIPE` ignored at shell entry
cannot be trapped, the heartbeat also checks `printf`'s exit status
(`printf 'H\0' || { kill "$pid"; exit 141; }`), which fails with `EPIPE` in that case. A cancel,
an idle timeout or a dropped connection therefore stops the in-flight `rm` within about 2 s. The parser keeps the last `S n`
without its `E n`; the report says "<item>: may be partly removed" for it and "not started" for
the rest. A partly removed cache is rebuildable, which is why v1 only offers caches.

### Scan (`cleanup/remote/scan.rs`)

stdin: `O <cwd>` per open pane cwd of that host's snapshot. Records: `U <uname>`, `F <df avail kib>`,
then per table row that exists: `S <row>`, heartbeats, `R <row> <realpath> <dev> <ino> <kib> <busy>`
or `E <row> <reason>`; Docker: `P <docker host> <daemon id>`, `I <image id> <kib>` per dangling
image (at most `MAX_REMOTE_IMAGES = 200`), `B <kib>` for the build cache. The script computes each
row's base from the host's environment with the same rules as `home/dirs.rs` (`$CARGO_HOME` or
`~/.cargo`, `$XDG_CACHE_HOME` or `~/.cache`, `$GOCACHE`, `$PIP_CACHE_DIR`, `$npm_config_cache`,
`$GRADLE_USER_HOME`, `$XDG_DATA_HOME`). A non-interactive SSH shell may not see variables set in an
rc file; such a cache is then not found, never mis-located, because the checks below still apply.
Rows are offered only when the per-item checks pass; `busy` marks a row whose `Running` program
runs (`ps -eo comm=` / `ps -eo args=`), which starts it unticked with the local "in use" reason.
A `ps` that fails or lists nothing (BusyBox has no `-e`) makes every row busy, fail-safe, and the
script says so once with a `W ps` record before the rows, so the drawer can explain why
(`Scanned::ps_unsupported`).

### Per-item checks, run by the deleting script itself

For `DevCache` rows, at scan and again immediately before `rm`:
1. The path re-derived from the row and the host environment is resolved in a subshell,
   `r=$(cd -P -- "$base/$suffix" && pwd -P)`, and that resolved path equals the sent path (which
   was resolved the same way at scan). Comparing resolved paths keeps a symlinked `$HOME` (for
   example `/home` linking to `/usr/home`) working.
2. It is a directory, not a symlink (`[ -d ] && [ ! -L ]`), owned by the SSH user (`[ -O ]`).
3. The resolved path `(cd -P -- "$p" && pwd -P)`, always in a subshell so the script's own
   directory never changes, equals `$p` itself: no symlinked component below the resolved base.
4. `stat -c '%d %i'` equals the scanned dev:inode.
5. It is not a mount point and holds none: no field 5 of `/proc/self/mountinfo` equals it or starts
   with it plus `/`. A path holding a space, tab or backslash (which mountinfo escapes) is refused
   rather than compared.
6. The row's marker, where the table has one (pip, go, uv, composer), is still present.
7. No `Running` program of the row runs now.
8. No open pane cwd sent as `O` is equal to it or inside it, the same rule as the local `inside`
   (each cwd resolved with `cd -P` when it exists; compared with a trailing `/`). A cache inside a
   pane's folder is not refused: that would refuse every cache whenever a pane sits at `~`. Pane
   cwds are what is protected, never what makes a path deletable.

**For R2.T3, from the R1.T2 review**:
- The removal script derives each row's base again on the host, from the host's environment, and
  compares the result with the sent path; the scanned path is never trusted as the thing to
  delete. This matters most for `Find::Itself` rows (pip, go), where the base itself is the
  cache: a changed `$GOCACHE` or `$PIP_CACHE_DIR` must make the item refused, not followed.
- `rm`, `du`, `stat` and `ps` run through `command -p` or by absolute path (`/bin/rm`, ...), so a
  shim in a user bin directory the `Host` prelude puts first on `PATH` cannot decide a deletion.
- Limit: a command stuck in uninterruptible sleep (`D` state, typically on a hung NFS mount)
  ignores `kill`, so neither the heartbeat's kill nor the deadline can stop it on the host; the
  deadline only ends our side, and the run reports the item as possibly partly removed.

Docker, pinned like `pin` does locally (`cleanup/remove/local.rs:391-398`): the script reads
`docker context inspect --format '{{.Endpoints.docker.Host}}'` and `docker info --format '{{.ID}}'`
and refuses the whole Docker part unless both equal the scan's `P` record; every command then runs
with `--host <that host>`. An image is removed with `docker image rm -- <id>` (never `-f`, so an
image a container uses is refused by Docker) only after `docker image inspect --format
'{{len .RepoTags}}'` still says 0. The build cache uses `docker builder prune -f`, as locally
(`local.rs:56`).

As built in R2.T4 (`cleanup/remote/docker.rs`):
- The endpoint is ranked as `cleanup::docker::resolve` ranks it (`DOCKER_HOST`, else the current
  context) and accepted only when it is the device's own system socket (`/var/run`) or the rootless
  one in `$XDG_RUNTIME_DIR`, compared by resolved folder; `tcp://`, `ssh://` or another socket
  (Docker Desktop's under `~/.docker` included) gives `W docker_elsewhere` and no Docker part, and
  an endpoint or daemon that does not answer gives `W docker_down`. Neither touches the dev caches.
- `I <image id> <bytes>` carries `.Size` in bytes (the parser rounds up to KiB), and
  `B <reclaimable>` carries Docker's own size text from `system df`, read with
  `cleanup::docker::parse_size`; a build cache that frees nothing or does not read is not offered,
  as on this machine. The parser refuses a `P` whose host is not `unix:///.../docker.sock` of plain
  parts or whose daemon id is not a plain word, a bad or repeated image id, more than
  `MAX_REMOTE_IMAGES` images, and any Docker record out of order.
- The pin lives on `Scanned::docker` (`DockerPin { host, daemon }`), not on each item: R2.T3
  sends it as the batch's `P` line. `docker::REMOVE` holds the removal's shell functions for the
  R2.T3 batch, which calls `docker_pinned host daemon` right before its Docker items (not once at
  the start of a long batch). It succeeds only while the endpoint text, its being this device's
  own socket (a socket, not a link) and the daemon id all still match, then sets `pinned_host`,
  the only endpoint the item functions use, and lists `--filter dangling=true` once, as the local
  clean up does. `remove_image n id kib` acts only on an id in that list whose `RepoTags` is still
  0, with `image rm` without force; `prune_build_cache n kib` runs `builder prune -f` (no `--all`)
  with `DOCKER_CONFIG` at an empty temp folder it removes afterwards, so a buildx `builder` alias
  cannot send it to another builder, and reports what `Total reclaimed space:` says (the scan's
  count when that line is missing or unreadable). Each prints one `E` record: `done`, `changed`
  (no longer dangling, or tagged), `gone` (only on Docker's "No such image"), `in_use` (only on a
  "conflict"), `failed` (anything else), or `endpoint` when nothing is pinned; on a pin mismatch
  the batch reports every Docker item as `endpoint`.
- Every docker call runs under `with_budget` (`docker_budget`, 30 s, for queries;
  `docker_change_budget`, 900 s, for `image rm` and the prune), so a hung daemon gives
  `W docker_down` in the scan and the dev cache rows are kept. An empty endpoint is
  `docker_down`; a rootless socket without `XDG_RUNTIME_DIR` to prove it is `docker_elsewhere`.
  Digest-only images are offered as on this machine.

### Removal (`cleanup/remote/removal.rs`)

stdin: `O <cwd>` lines, `P <docker host> <daemon id>` when Docker items are ticked, then
`D <n> <row> <dev> <ino> <kib> <path>`, `M <n> <kib> <image id>`, `C <n> <kib>` (build cache;
each line carries the scan's KiB, which `done` echoes for a dev cache), then a closing `Z`; at
most `MAX_REMOTE_BATCH = 256` items for a run the user confirmed and `AUTO_REMOTE_BATCH = 16` for
an automatic run (`removal::Trigger`). A larger selection is split into batches, each with its
own pin, checks and SSH connection. The small automatic batch bounds what a link that dies
silently lets the device remove unheard: the device notices only when a write fails, while the
local side notices within the 20 s idle limit (the SSH policy already sets
`ServerAliveInterval=15`, `ServerAliveCountMax=6`) and starts no further batch. The script reads
and checks the whole request first: any line it does not expect, or a request without its `Z`,
prints `W input` and removes nothing; it prints `W root` as root and `W tools` when `rm`, `stat`,
`ps`, `id`, `df`, `awk` or `grep` is not in `/usr/bin` or `/bin`, or `rm` lacks
`--one-file-system` (BusyBox). Docker's budgets are fixed in the script, never read from the
device's environment. Records: `S <n>`, heartbeats, `X <n>` right before `rm` runs, `E <n> <done|gone|changed|replaced|partly|in_use|open|mount|link|moved|name|home|owner|writable|marker|endpoint|failed> <kib freed>`
(`endpoint`: the Docker pin no longer holds; `replaced`: another folder at the path than the scanned
dev and inode; `partly`: `rm` failed or hit its budget; `failed` before `rm` ran; `owner` also for
a parent another user owns, `writable` for a parent without the sticky bit that others can write, or that a group other
than the user's primary group (`id -g`) can write; umask 002 makes the user's own group writable), and
a last `F <df avail kib>` for the before/after line. Once a record or a
heartbeat cannot be written the script exits, so a cancel or a connection the device sees close
stops it before the next item (a link that dies silently stops it only when a write fails). The
result parser keeps every `E` it read; the item whose `X` it read becomes "may be partly removed"
and the rest "unconfirmed, scan again", while a `W` refusal and batches never sent stay "not started".
`running_now` drops `ps` lines holding the scripts' first line, `self_mark=ofa-cleanup-script`,
because the script text, passed as a shell argument, names every row's programs.

The trusted `rm` is GNU rm only: `/usr/bin/rm` or `/bin/rm` when `--version` says GNU coreutils,
else `/usr/bin/gnurm` (Ubuntu's name for GNU rm when `rm` is diverted to uutils), else `W tools`;
uutils `rm` accepts `--one-file-system` without honouring it. The parent's owner and mode are
checked inside the `rm` step, on `.` after `cd -P`/`pwd -P`, so they apply to the pinned folder.
That step's end maps `3` to `replaced`, `4` (a check failed before `rm`) and `141` to `failed`, and
anything else, a signal during `rm` included, to `partly`.

Known limit, accepted in review: when the user's primary group is shared (for example `users`
with umask 002), another member can write the cache's parent, and a millisecond race between the
dev/inode `stat` and `rm` remains. Future hardening: `mv` the cache into a fresh private
(0700) folder in the same parent, check it there, and `rm` it from inside that folder.

**R3.T5 brief (from the R2.T3 review):** pass `removal::Trigger` derived from the run's origin
(the automatic clean up's schedule, its after-scan run and the phone's run now give
`Trigger::Automatic`; a removal the user confirmed in the drawer gives `Trigger::User`), never a
literal at the call site. Amended in R3.T5 (coordinator, 2026-12-27): until the auto-cleanup
plan's P6, no automatic, scheduled or phone path may reach the remote remover at all; the
derivation gives no trigger for them and three gates (after-scan, revalidate, start) refuse, each
tested. The test that those paths are chunked by `AUTO_REMOTE_BATCH` moves to P6.

Amended after the R3.T5 review (coordinator, 2026-12-27):

- The run also pins the device the script runs on. The scan emits `N <id>` from
  `/etc/machine-id`, else `/proc/sys/kernel/random/boot_id` (32 lowercase hex digits or a
  36-character UUID, checked by both sides). The removal request carries it as `N <id>` before
  `Z`; the removal script reads its own id and answers `W device` on a mismatch or when it has
  none, before deleting anything. A scan that named no id sends no removal at all.
- A busy cache is listed without a tick box, since the removal refuses it before sending: the
  confirm dialog lists exactly the request's `D`/`M`/`C` lines.
- The pane folders sent are those of every connected endpoint with the same SSH target, and a
  rescan (after a removal, or of a stale hidden drawer) scans the pinned endpoint, not the one
  shown now.
- Deferred: per-item progress during a removal on an SSH device. The batch's `S`/`E` records
  are parsed by the removal's own sink, and forwarding them needs a progress callback through
  `remove_with`, `run_batch` and the parser; until then the drawer shows a generic "Removing…".

Amended after the R3.T5 round-2 review (coordinator, 2026-12-27):

- The device id is `machine:boot`, from `/etc/machine-id` and
  `/proc/sys/kernel/random/boot_id`, or the one of them that holds a valid id. Cloned machines
  that share a machine id still differ by their boot id. A reboot between the scan and the
  removal changes it, so that removal refuses (`W device`) and the user scans again.
- A scan that named no id lists its lines without tick boxes, under "This device cannot be
  identified, so removal is unavailable.", and an AI pick ticks none of them.
- Limit: the id pins that the scan and the removal ran on the same device. It does not prove
  that this is the device the Herdr session's endpoint shows: both scripts run over the same
  `ssh` target, and nothing ties that target to the session's machine beyond the user's SSH
  config. Folders that panes have open are matched by the endpoint's SSH target text, so the
  same device reached under another alias or by its IP is not matched, and its pane folders
  are not sent as open. Clones are not always told apart either: containers on one Docker host
  share its boot id, and images can carry the same machine id or none, so two such devices may
  name themselves alike.

## Window, phone and CLI

- `scan_cleanup` builds a remote scan when `pr_origin()` is `Origin::Ssh(_)`, the endpoint is
  connected and its target is SSH; `NotLocal` stays for WSL and sockets. The scan runs through
  `background_run::start` under the same `static SCAN: Slot` as the local scan, so a local and a
  remote scan never run at once; the open pane cwds are read from the pinned snapshot on the UI thread and
  sent as data.
- The report shows the two groups, the "Not available on SSH devices yet" line, and the host in the
  title and in the confirm dialog. A host switch during a remote removal does not move it: the pin
  keeps it on its host (the background run plan hides the drawer instead of closing it; until that
  lands, closing cancels as today).
- Phone: `GET /api/cleanup` and `ofa cleanup status` gain `host` (the SSH target, or absent for this
  machine). The 2026-11-29 exception covers confirming on the phone for "the computer's"
  user-level groups only, so a phone `remove` for an SSH scan is refused with "Confirm a clean up on
  an SSH device at the computer" (user decision 2026-12-26, open question 1). The auto-cleanup
  plan keeps the same line: the phone cannot turn SSH devices on for automatic runs, and its
  run-now covers this machine only. No new AGENTS.md exception.
- Docs: `README.md` (Clean up line), `docs/user-guide.md`, `docs/remote.md`, `docs/cli.md` (`host`
  field), `skills/ofa-browser/SKILL.md` (clean up row mentions the SSH device).

## Phases and tasks

| Task | Files | Work | Done when | Done command | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| R1.T1 (Base: c7a0b4b9) | `teleport/host.rs`, `cleanup.rs`, `cleanup/remove.rs`, `cleanup/remove/{local,selection}.rs`, new `cleanup/remote.rs` (+ `Error`), `cleanup/ai_pick.rs`, `cleanup/auto.rs`, `cleanup/overview.rs`, `window/cleanup_drawer.rs`, new `window/cleanup_drawer/remote.rs`, `window/cleanup_drawer/{rows,pick,reasons,removal,revalidate,group_view}.rs`, `window/cleanup_drawer/phone/lines.rs`, `i18n/vi/window.tsv` (`RunPin` already in `cleanup/pin.rs`) | `Host::stream` pub(crate); `RunPin`; `Target::Remote` and its match arms; remover dispatch on `Origin`; `NotLocal` only for WSL/socket | dispatch tests: local remover refuses `Remote`, remote refuses others; target selection tests | `cargo test -p ofa --locked -- cleanup::tests::remote_target cleanup::tests::remove` | critical | opus high | opus high + advisor |
| R1.T2 (Base: a7e85ab5) | new `cleanup/remote/table.rs`, `script.rs`, `parse.rs`, `scan.rs`, `cleanup/remote/tests/{table,parse,scan}.rs` | table from `HOME_GROUPS`; scan script; NUL parser; heartbeats; `uname` gate | parse and scan tests below green with a fake runner | `cargo test -p ofa --locked cleanup::remote::tests` | critical | opus high | opus high + advisor |
| R2.T3 (Base: e07ec121) | new `cleanup/remote/removal.rs`, `cleanup/remote/removal/{script,parse}.rs`, `cleanup/remote/tests/{removal,remove_fake,remove_input,remove_script}.rs` | removal script with the 8 checks, per-item results, `set -eu` guards, PIPE trap, idle limit, cancel report | remove and cancel tests green | `cargo test -p ofa --locked cleanup::remote::tests` | critical | opus high | opus high + advisor |
| R2.T4 (Base: 0d4d1835) | new `cleanup/remote/docker.rs`, `cleanup/remote/tests/docker.rs` | dangling images, build cache, pin, `image rm` without `-f` | docker tests green | `cargo test -p ofa --locked cleanup::remote::tests::docker` | high | opus medium | opus high |
| R3.T5 (Base: 2d452ce0) | new `window/cleanup_drawer/remote.rs`, `window/cleanup_drawer/view.rs`, `rows.rs`, `i18n/vi/window.tsv`, `window/cleanup_drawer/tests/remote.rs` | remote scan/removal wiring, groups, unavailable line, host in title and dialog, `df` line | gpui tests green; screenshots | `cargo test -p ofa --locked window::cleanup_drawer::tests::remote` | high | sonnet high | opus medium |
| R3.T6 (Base: 385eca60) | `remote/cleanup.rs`, `window/cleanup_drawer/phone.rs`, `control/*/cleanup*`, docs above, `remote/tests/*`, `control/tests/*` | `host` field; phone refuses remote remove; docs | protocol/remote tests; `git diff --check` | `cargo test -p ofa --locked -- remote::tests control::tests` and `git diff --check` | normal | sonnet medium | opus medium |

Order: R1.T1, then R1.T2 ∥ R2.T4, then R2.T3, then R3. `window/cleanup_drawer.rs` is about 600
lines since the auto-cleanup plan's P0.T0 moved group rendering out; new drawer code still goes in
`window/cleanup_drawer/remote.rs`. `just ci` per task.

Notes from R1.T1's review, for R3 and the auto-cleanup plan's P6:
- `revalidate::open_now` checks a remote `DevCache` path against the pane folders it is given; the
  caller must give only the pinned SSH device's pane folders, never this machine's or another
  device's.
- `cleanup::auto::allowed` accepts remote items like local ones and never checks the SSH scope, so
  every P6/R3 entry point that runs an automatic clean up on an SSH device gates on `scopes.ssh`
  and its consent itself.
- `cleanup/auto.rs` builds its `Selection` without an origin (this machine); P6 sets it with
  `with_origin`.

Phases check: every task row above has an id (R1.T1-R3.T6), its files, a done criterion, a done
command (the focused `cargo test` filter it adds, run before `just format` and `just ci`), and a
worker and reviewer model with effort.

## Tests (deterministic; injected runner fakes the host, as `cost/remote.rs:88-101` does)

- `cleanup/remote/tests/table.rs`: the remote rows are exactly the ticked rows of the first
  `HOME_GROUPS` group (compared against the source list, no hard-coded count); every row has a
  fixed ASCII suffix.
- `parse.rs`: names with a newline or a tab, non-UTF-8 bytes, a path starting with `-`, a control
  byte in a field, a forged extra record, a wrong field count, an unknown tag, an item number not
  requested, an output past the limit, a bad image id.
- `scan.rs`: non-Linux `uname` refused; missing rows skipped; `busy` rows start unticked; image cap;
  an open pane cwd with a control byte refuses the run; stdin carries the cwds and the script text
  holds no path.
- `remove.rs`: each of the 8 checks failing yields its own `E` reason and the next item still runs
  (partial failure under `set -eu`); a symlink swapped in after the scan; a mount point inside the
  path; a pane opened inside a cache since the scan; per-item results in order.
- `cancel.rs`: cancel mid-`rm` reports that item "may be partly removed" and the rest "not
  started"; idle timeout during `rm` with heartbeats stopped; SSH dropped mid-batch; a batch over
  `MAX_REMOTE_BATCH` split into batches, each re-pinned.
- `docker.rs`: a sleeping fake `docker` (and `ps`) keeps heartbeats flowing and is not killed by
  the idle limit, while one that hangs without the wrapper would be; pin mismatch refuses the
  Docker part only; a tagged image since the scan is skipped;
  `image rm` never gets `-f`.
- `window/cleanup_drawer/tests/remote.rs`: SSH endpoint scans remotely, WSL/socket keep `NotLocal`;
  removal refused when the pinned endpoint is gone, retargeted, disconnected or its `boot_id`
  changed; dialog names the host.
- `cleanup/tests/remote_target.rs`: `is_safe_auto`, `FreedGroup::of`, `ticked_by_default` for each
  `remote::Item` (busy rows unticked and not safe).
- `remote/tests`: `host` field; phone remove for an SSH scan refused.
- A shell-level test runs both scripts with `/bin/sh` (dash where present) against a temp `HOME`
  with fake `docker`, `ps` and `stat` on `PATH`, so the script text itself is exercised, not only
  the parser.

## Manual QA (not done)

- [ ] SSH Linux host: scan shows the dev caches and Docker groups and the unavailable line; delete
  two caches; the report and free space are right; the dialog names the host.
- [ ] Cancel during a large `rm`: the remote `rm` stops within a few seconds (`pgrep rm` on the
  host); the report names the item in progress.
- [ ] A pane open in `~/.cargo/registry/src/...`: that row is refused as open.
- [ ] macOS host: refused with the Linux-only message.

## Risks

Deleting files on another machine: every item re-checked by the script immediately before `rm`;
no globs; NUL output; paths on stdin; bounded output and batch; cancel stops the in-flight `rm`.
Remaining: a path component swapped by the user's own processes between check and `rm` (all
components below `$HOME` are the user's own); a cache moved by an rc-file variable is not found.

## Open questions (defaults)

1. May the phone cause deletion on an SSH device (confirm a manual clean up there under
   `confirm_on_phone`, turn SSH devices on for automatic runs, or include them in a run now)?
   Decided by the user 2026-12-26: no. The phone never causes deletion on an SSH device;
   turning SSH devices on for automatic runs happens only on the computer. No new exception.
2. macOS hosts: two-branch `stat` and no mountinfo (`mount` parsing). Default: after v1.
