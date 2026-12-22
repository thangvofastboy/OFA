# Clean up: project artifacts in all of $HOME, more dev caches, snap leftovers, logs

Status: plan reviewed 2026-12-21 (advisor 3 rounds). User approved 2026-12-21: the four deviations (no root-owned /var/tmp, flatpak runtimes deferred, no ~/.android, no ~/.cache/*/logs) and execution by subagents per the table, in parallel with the dispatch hub.
Path: full (deletes user data, runs privileged commands, changes the control protocol)

User request (2026-12-21, Vietnamese): "quét luôn các app build artifacts & project temp files, developer tools &
build caches, snap revisions & cache, system & user logs, ...".

User decisions (2026-12-21):

- Project build artifacts: scan the whole `$HOME`, not only Herdr checkouts.
- Root items: yes, through pkexec, like apt and the journal.
- Platform: Linux only.
- Order: this work runs in parallel with the agent dispatch hub (`crates/ofa/src/tasks/**`, `ledger/**`). No task
  here edits those files. The shared hotspots are listed under "Merge hotspots".

Line numbers are from the working tree on 2026-12-21: HEAD `36c1cf19` plus uncommitted dispatch-hub work, which does
not touch `cleanup/`. Each was checked by a grep for its symbol. P0.T1 checks them again before work starts. Paths
are relative to `crates/ofa/src/` unless they start with `android/`, `docs/` or `skills/`.

## Goal and scope

The Clean up drawer offers four more kinds of reclaimable space:

1. **Project build artifacts anywhere under `$HOME`.** Today it scans only Herdr checkouts. New artifact kinds are
   added, and `.next`, `.turbo` and `dist` are offered for the first time.
2. **More developer tool caches:** pnpm, uv, poetry, composer, ccache, sccache, Playwright and Cypress browsers, and
   Rust toolchains that are not the default.
3. **Snap leftovers.**
   - In the user's folders: snap app caches, and the data of snap revisions that are no longer installed.
   - As root: snapd's download cache.
   - Old disabled snap revisions are already offered (`Part::Snaps`).
4. **Logs, crash data and other temp files.**
   - In the user's folders: `~/.xsession-errors.old`, old files in `~/.local/state/*/log(s)`, flatpak app caches,
     the user's own old entries in `/var/tmp`, and `.Trash-$UID` on other mounts.
   - As root: rotated files under `/var/log`, crash reports in `/var/crash`, and systemd core dumps.

Everything keeps the current contract (`cleanup.rs:1-7`):

- The scan only reads. One exception, added by PD: it writes OFA's own Docker activity file (see "Activity samples").
- Removal accepts only what a scan offered and checks each item again first.
- Root work runs only through the pkexec helper, with fixed flags and validated arguments.

## Deviations from the request

Each item below was asked for, or listed in the gap inventory, and is **not** done in this plan. Each has a reason
and a default. Open questions 1-3 let the user overrule the first three.

- **Root-owned entries in `/var/tmp`.** The user answered "yes" to root items, and `/var/tmp` was in that list.
  - Root-owned `/var/tmp` entries belong to system services.
  - `systemd-tmpfiles-clean.timer` already ages them out by each package's own rules.
  - No fixed `find` pattern can tell a stale entry from one a service still needs.
  - The user's own `/var/tmp` entries are offered (no root needed).
- **Flatpak unused runtimes.** `flatpak uninstall --help` (checked 2026-12-21) offers `--unused` and `-y` but no dry
  run, so no preview can be proven read-only. Flatpak app caches (`~/.var/app/*/cache`) are offered.
- **Android SDK leftovers and `~/.android`.** That folder holds signing keys (`debug.keystore`,
  `ofa-remote-release.p12`, seen 2026-12-21). AVDs hold emulator user data.
- **`~/.cache/*/logs` as separate rows.** Those folders already sit inside a `Find::Others` entry
  (`cleanup/home/find.rs:333`). A nested row would count them twice.
- **`coredumpctl`.** It is not on this machine's `PATH`. Core dumps are found through their directory.

## Non-goals (not planned)

- macOS and Windows. The new home rows and the walk are `cfg(target_os = "linux")`, like `cleanup/home.rs:10-19`.
- The bazel cache. It stays an unticked `Others` entry.
- Changing which ignored files make a merged worktree "kept". `REBUILDABLE` keeps its current names; see
  "REBUILDABLE is shared".
- Moving VS Code and JetBrains logs out of the IDE group. Their kinds are already on the wire.
- A new `ofa cleanup` command. `cleanup open` and `cleanup status` already cover scanning and reading. Removal stays
  behind the drawer's own confirmation (AGENTS.md "Command Line"; `docs/cli.md:300-306`).

## Expected behaviour, by example

### Drawer (Linux, after a scan)

```
Build caches                                              ≥ 12.4 GB
  [x] ~/Documents/Project/OFA/target                         9.8 GB   Rust
  [ ] ~/work/shop/node_modules                               1.1 GB   Not in a Herdr workspace
  [ ] ~/work/shop/.next                                      310 MB   Not in a Herdr workspace
  [ ] ~/work/shop/dist                                        40 MB   Build output (ignored by Git)
  [ ] ~/work/ml/.venv                                        640 MB   Python environment: may hold packages you installed by hand
  [ ] ~/Downloads/demo/node_modules                          220 MB   Not in a Git repository
  [ ] ~/work/api/.pytest_cache                               1.2 MB   A program is working in this project
Dev tool caches
  [ ] Rust toolchain 1.99.0-x86_64-unknown-linux-gnu         1.3 GB   Not the default toolchain; a project may pin it
  [ ] pnpm store                                     up to   2.1 GB   Installed packages keep their files
  [x] uv                                                     900 MB
  [ ] Playwright browsers                                    1.6 GB   Downloaded again when tests need them
App caches
  [ ] flatpak cache (com.bitwarden.desktop)                   80 MB
  [ ] snap cache (snap-store/common)                          72 MB
  [ ] snap data (code/285)                                   410 MB   Data of a revision no longer installed
Trash and old temp files
  [ ] /var/tmp/build-1234                                    120 MB   Untouched for over a week
  [ ] Trash on /media/u/USB                                  300 MB   Everything you moved to the Trash there
Logs
  [ ] ~/.xsession-errors.old                                   2 MB
  [ ] state logs (goose/logs)                                 12 MB   Only files older than a week
System (administrator)                                    🔒
  [ ] Rotated system logs                                     38 MB   Old compressed and numbered log files; current logs stay
  [ ] Crash reports                                          210 MB
  [ ] Core dumps                                             1.4 GB
  [ ] Snap download cache                              size unknown   Only snapd can read it
```

`OFA` is a Herdr workspace, so its `target` starts ticked. `~/work/shop` was found by the `$HOME` walk, so its
artifacts start unticked (open question 11). The wording shows intent; P1.T3 sets the exact strings. Row names with a `(…)` suffix come from the existing
`Find::At` `*` naming (`cleanup/home/find.rs`, `source`).

### Command line (`ofa cleanup --wait 300`)

```
Build caches: 7 found, ≥ 12.4 GiB (not all of it could be read)
  /home/u/Documents/Project/OFA/target (9.8 GiB)
  /home/u/work/ml/.venv (640 MiB, not in a Git repository)
  ...
Your caches and temp files: 11 found, up to 7.1 GiB
  dev tool cache Rust toolchain 1.99.0-x86_64-unknown-linux-gnu (1.3 GiB)
  log state logs (goose/logs) (up to 12 MiB)
  ...
System: 4 found, ≥ 1.6 GiB
  rotated system logs (38 MiB)
  snapd download cache (size unknown)
```

The second line is an example of a line printed only when `outside_repo` is true; this `.venv` is in a repository
in the drawer example.

The JSON gains:

- new `CacheLine.kind` values: `coverage`, `dist`, `mypy_cache`, `next`, `parcel_cache`, `pytest_cache`,
  `ruff_cache`, `tox`, `turbo`, `venv`;
- `"outside_repo": true`, sent only when true;
- new `ItemKind` values: `coredump`, `crash_report`, `rotated_logs`, `snap_user_data`, `snapd_cache`, `user_log`;
- the group `logs`;
- the system parts `rotated_logs`, `crash_reports`, `coredumps` and `snapd_cache`.

### Phone (`GET /api/cleanup`)

Example `lines` entries:

```json
{"group":"caches","id":3,"kind":"cache","name":"/home/u/work/shop/node_modules","phone":true,"size":{"bytes":1181116006,"exact":true},"ticked":false}
{"group":"caches","id":5,"kind":"cache","name":"/home/u/work/ml/.venv","phone":false,"size":{"bytes":671088640,"exact":true},"ticked":false}
{"group":"logs","id":21,"kind":"user_log","name":"state logs (goose/logs)","phone":true,"size":{"bytes":12582912,"exact":true},"ticked":false}
{"group":"rotated_logs","id":30,"kind":"rotated_logs","name":"","phone":false,"size":{"bytes":39845888,"exact":true},"ticked":false}
```

The phone treats `group` and `kind` as opaque words (`android/.../CleanupModels.kt:28`). `CleanupVisuals.kt` falls
back with `else ->` at `:79` (colour) and `:547` (label).

These lines are `phone: false`, so a phone can never tick them:

- every system part (unchanged);
- every `Cache` that fails `Cache::phone_ok()`: a kind not ticked by default (`venv`, `dist`, `coverage`, `tox`),
  or an artifact outside a repository;
- `snap_user_data`.

## Current code (verified 2026-12-21)

### Project caches

- `cleanup.rs:68` `Kind` has `Cargo`, `Gradle`, `GradleBuild`, `Node` and `Python`.
- `cleanup.rs:87` `REBUILDABLE` maps names to `Option<Kind>`. `.next`, `.turbo` and `dist` map to `None`, so they
  are never offered.
- `merged_cleanup.rs:264` `keeps_ignored_files` uses `crate::cleanup::rebuildable`. An ignored path under any
  `REBUILDABLE` name does not keep a merged worktree from removal.
- `cleanup/caches.rs`:
  - `:43` `Cache { kind, path, root, size }`.
  - `:77` `kind_of`. Its `Kind::Python => true` means `__pycache__` has no marker.
  - `:106` `find_within`: `MAX_DEPTH` 8, `MAX_DIRECTORIES` 50,000 per root, no link following. It stops at `.git`,
    `node_modules` and nested repositories.
  - `:220` `git_allows` and `:322` `scan_root`.
- `cleanup/scan.rs`:
  - `:29` `ROOT_DEADLINE` is 60 s per Herdr root, inside the `Phase::Caches` loop (`:265-284`).
  - `:155` `Phase::STEPPED`.

### Home groups

- `cleanup/home/table.rs`:
  - `Base` has 10 variants. `Find` is `At`, `Itself`, `Others` or `Temp`.
  - `Marker` only decides ticking, never offering. Its doc says "Without it an entry is still offered, unticked",
    and `find.rs` uses it only in `ticked: … && marked(..)` (`:270`).
  - `:110` `const CARGO`.
  - `:141` `HOME_GROUPS` is ordered and not keep-sorted, because users see the order.
  - `Others` already offers every unclaimed `~/.cache` child unticked: `ms-playwright`, `pnpm` and `uv` are such
    entries on this machine today.
- `cleanup/home/dirs.rs:45` `from_env`, and `:92` `protected() -> [&Path; 8]`.
- `cleanup/home/find.rs`: `:72` `scan_in`, `:199` `source`, `:279` `offerable`, `:333` `others`.
- `cleanup/home.rs`:
  - `:44` `DEADLINE` is 60 s for all home groups, sizing included.
  - `:48` `Scope` is `OldFiles`, `Temp`, `Trash` or `Whole`.
  - `:86` `Entry`.

### Removal

- `cleanup/remove/local.rs:491` `remove_cache` always runs `git_allows`.
- `cleanup/remove/home.rs` (700 lines) removes through file descriptors. It also holds `read_mountinfo` and
  `refuse_mounts`.
- `cleanup/remove.rs:13-18` declares `mod home; mod local; mod outcome; mod selection; mod system;`.

### System groups and the helper

- `cleanup/system.rs` (728 lines):
  - `:80` `Part` is `AptCache`, `Packages`, `Snaps` or `Journal`.
  - `:129` `Entry`.
  - Previews read the file system unprivileged: `deb_size` at `:649` and `journal_blocks` at `:685`.
- `cleanup/remove/system.rs` (985 lines, 15 under the limit):
  - `:629` `batch_flags`.
  - `:648` `single_program_args`: a batch with one op runs that program directly through pkexec, **without the
    helper script**.
  - `:697` `run_batch`, `:754` `finish_batch` and `:894` `apt_freed`.
- `cleanup/polkit.rs`:
  - `:17` `HELPER_VERSION` V3, and `:39` `HELPER_SCRIPT`.
  - `:179` `remembered_command_lines` lets only apt clean and the journal vacuum through without a password.
  - `:217` `batch_args(apt_clean, packages, snaps, journal)`.
  - `:274` `stale_helper_installed`.
- `cleanup/tests/polkit.rs:194` tests the helper's argument checks by running `inline_batch_script()` under
  `/bin/sh -c` with bad arguments and expecting exit 2. The helper calls programs by absolute path, so a test
  cannot stub them through `PATH`.

### Reports, wire and UI

- `cleanup/report.rs:21` is the `groups!` macro. `Group::System(SystemPart)` is `#[serde(untagged)]` and comes
  last. `:69` is `From<ItemKind>`.
- `cleanup/overview.rs`:
  - `:20` `MAX_ENTRY_LINES` is 25, and all home groups share one overview `home` group.
  - `:144` `CacheLine`. The caches group keeps its first 50 lines in scan order.
  - `:519` `ItemKind` (keep-sorted) and `:592` `size_bound`.
- `cleanup/ai_pick.rs:42` `is_safe_auto`: a `Cache` and a `System` target are always safe.
- `window/cleanup_drawer/pick.rs`:
  - `:46` `ticked_by_default`: a `Cache` is ticked unless it is open.
  - `:331` holds the AI group names.
- `window/cleanup_drawer/phone/lines.rs`:
  - `:14` `from_phone`: every `Cache` and `Home` target may go to the phone.
  - `:85` `picked`.
  - The phone's per-group caps follow the listing order.
- `window/cleanup_drawer/rows.rs:40-90` is the drawer `Group`, with parallel `id`, `header_id`, `of` and `title`.
  `palette.rs:14` holds the colours.
- `control/client/cleanup/text.rs:62` `named`, and `:223` the system part names.
- `control/protocol.rs:27` `PROTOCOL_VERSION = 7`.
- `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/CleanupModels.kt:224-227` `smartRulePick` is a
  fallback used only against an older PC app that lacks `POST /api/cleanup/ai-pick`. Such an app never sends the
  new kinds.
- Android strings: `android/app/src/main/res/values/strings.xml` and `values-vi/strings.xml` hold
  `cleanup_group_*`.

### Machine facts (2026-12-21)

- `rustup` is at `/snap/bin/rustup`, not under `/usr/bin`. `~/.rustup/settings.toml` has `default_toolchain`.
- This repo's `rust-toolchain.toml` pins `1.96.1`.
- Snap revisions are mounted at `/snap/NAME/REV`, and `current` is a link.
- `~/snap/NAME/{REV,common}` exist.
- `/var/lib/snapd/cache` is `drwx------ root`. `/var/crash` is `drwxrwsrwt`.
- `/var/lib/systemd/coredump` is `drwxr-xr-x`.
- `/var/log` is `drwxrwxr-x`, with 91 rotated files at depth 2 or less, `/var/log/journal` included.
- `toml` is already a dependency (`crates/ofa/Cargo.toml:52`).

## Design

### Where each item lives

New items are home-table rows where the existing `Find` and `Scope` can express them. Three new `Find` variants are
added where an item needs a check at offer time that the table cannot state. A new `SystemPart` is added per root
command.

| Item | Where | Kind / group | Default tick | Phone | Root | Re-check before removal |
|---|---|---|---|---|---|---|
| `.venv` (`pyvenv.cfg` inside) | walk | `Kind::Venv` / Caches | no | no | no | marker; git (in repo) or outside-repo rule |
| `.pytest_cache`, `.mypy_cache`, `.ruff_cache` (`CACHEDIR.TAG` inside) | walk | `Kind::{PytestCache,MypyCache,RuffCache}` / Caches | yes, if safe | if safe | no | same |
| `.tox` (parent has `tox.ini`, or `pyproject.toml`/`setup.cfg` holding `[tox`, read at most 64 KiB) | walk | `Kind::Tox` / Caches | no | no | no | same |
| `coverage` (parent `package.json`; inside `lcov.info`, `coverage-final.json` or `lcov-report/`) | walk | `Kind::Coverage` / Caches | no | no | no | same |
| `.parcel-cache` (parent `package.json`) | walk | `Kind::ParcelCache` / Caches | yes, if safe | if safe | no | same |
| `.next` (parent `package.json`, and `.next/BUILD_ID` or `.next/cache`) | walk | `Kind::Next` / Caches | yes, if safe | if safe | no | same |
| `.turbo` (parent `turbo.json` or `package.json`) | walk | `Kind::Turbo` / Caches | yes, if safe | if safe | no | same |
| `dist` (parent `package.json`) | walk, **repo only** | `Kind::Dist` / Caches | no | no | no | still in a repo that ignores it |
| Cargo / Gradle / Node / `__pycache__` found by the walk | walk | existing kinds | yes, if safe | if safe | no | same |
| pnpm store `$XDG_DATA_HOME/pnpm/store` (ticks only with `Marker::Any["v3","v10","v11"]`) | row | DevCache | no | yes | no | home re-check |
| pnpm metadata `~/.cache/pnpm` | row | DevCache | yes | yes | no | home re-check |
| uv `~/.cache/uv` (ticks only with `CACHEDIR.TAG`) | row | DevCache | yes | yes | no | home re-check |
| poetry `~/.cache/pypoetry/cache`, `.../artifacts` (never `virtualenvs`) | 2 rows | DevCache | yes | yes | no | home re-check |
| composer `~/.cache/composer` (ticks only with `Any["repo","files"]`) | row | DevCache | yes | yes | no | home re-check |
| ccache `~/.cache/ccache`, sccache `~/.cache/sccache` | 2 rows | DevCache | no | yes | no | home re-check |
| Playwright `~/.cache/ms-playwright`, Cypress `~/.cache/Cypress` | 2 rows | DevCache | no | yes | no | home re-check |
| Rust toolchains `$RUSTUP_HOME/toolchains/*`, **offered only** when not `default_toolchain` and not an `[overrides]` value | `Find::Toolchains` | DevCache | no | yes | no | new `Scope::Toolchain`: still not default or override |
| flatpak app caches `~/.var/app/*/cache` | row | AppCache | no | yes | no | home re-check |
| snap app caches `~/snap/NAME/common/.cache`, and `~/snap/NAME/REV/.cache` for a mounted REV | `Find::Snap(SnapFind::Caches)` | AppCache | no | yes | no | home re-check |
| snap old revision data `~/snap/NAME/REV`: `/snap/NAME` exists, `/snap/NAME/REV` does not; never `current` or `common` | `Find::Snap(SnapFind::OldRevisions)` | `ItemKind::SnapUserData` / AppCaches | no | **no** | no | new `Scope::OldRevision`: still not mounted |
| `/var/tmp` entries the user owns, whole tree older than 7 days | row, `Base::VarTmp`, `Find::Temp` | TempEntry / TempFiles | no | yes | no | existing `Scope::Temp` |
| `.Trash-$UID` and `.Trash/$UID` at each local mount's top | `Find::MountTrash` | Trash / TempFiles | no | yes | no | existing `Scope::Trash` |
| `~/.xsession-errors.old` | row | `ItemKind::UserLog` / Logs (new) | no | yes | no | home re-check |
| `$XDG_STATE_HOME/*/log` and `*/logs`: files older than 7 days | 2 rows, `Scope::OldFiles` | UserLog / Logs | no | yes | no | existing `OldFiles` |
| rotated `/var/log` files | `Part::RotatedLogs` | `rotated_logs` / System | no | no | yes | directory checks in the helper; fixed `find` |
| `/var/crash/*.crash`, `*.upload`, `*.uploaded` | `Part::CrashReports` | `crash_report` | no | no | yes | same |
| `/var/lib/systemd/coredump/core.*` | `Part::Coredumps` | `coredump` | no | no | yes | same |
| `/var/lib/snapd/cache/*`, regular files only | `Part::SnapdCache` | `snapd_cache` | no | no | yes | same |

"If safe" means `Cache::safe()`: the kind is ticked by default, the artifact is in a repository, it sits in a Herdr
checkout (not only found by the `$HOME` walk), and no process works in its project. "Open" in a Herdr pane also
keeps the item unticked, as today. Every artifact the walk finds starts unticked (open questions 7 and 11). The Phone
column uses `Cache::phone_ok()`, which drops the walk and busy conditions (see "Tick, AI and phone rules").

### Project artifacts in `$HOME` (P2)

`cleanup/projects.rs` holds the wiring and its `Error` enum. `cleanup/projects/walk.rs` holds the walk. Both are
Linux only; on other platforms the walk returns nothing, as `home::scan` does (`cleanup/home.rs:175`). P1.T2
creates both files with stubs, and P2.T2 fills them.

**Kinds and markers.** The table goes in `cleanup.rs` (P1.T2), and the markers go in `cleanup/caches.rs` `kind_of`
(P2.T1).

- `Kind` gains `Coverage`, `Dist`, `MypyCache`, `Next`, `ParcelCache`, `PytestCache`, `RuffCache`, `Tox`, `Turbo`
  and `Venv`, kept sorted. On the wire they are snake_case.
- A new table, `ARTIFACTS: &[(&str, Kind)]`, kept sorted, maps each directory name to its kind.
- `kind_of(parent, name)` keeps its signature and reads `ARTIFACTS`.
  - In P1.T2, each new kind's arm returns `false`, so nothing new is offered until P2.T1 writes its marker.
- `__pycache__` gets a marker, in and out of a repository alike: every direct child is a regular `*.pyc` file, and
  at most 4,096 are read (`pycache_only_pyc`, called from `kind_of`). Python writes only `.pyc` files there, so this
  never refuses a real cache. `kind_of` keeps no repo flag, and the walk and `remove_cache` get the check through it.
- `Kind::ticked(self) -> bool` is false for `Coverage`, `Dist`, `Tox` and `Venv`.
- `Kind::outside_repo(self) -> bool` is false for `Dist` and `GradleBuild`. `build/` and `dist/` are names too common
  to trust without Git, so they are offered only in a repository that ignores them.

**REBUILDABLE is shared.** `merged_cleanup::keeps_ignored_files` uses it to decide that a merged worktree's ignored
files are not precious. Adding `.venv`, `coverage` or `.tox` would quietly let a worktree holding a hand-built venv
be removed. So:

- `REBUILDABLE` becomes `&[&str]` and keeps exactly today's eight names (P1.T2).
- `rebuildable()` keeps its signature.
- A test pins the list and asserts `!rebuildable(".venv")`.
- The existing `cleanup/tests.rs:141-155` test (every `Kind` is listed) checks `ARTIFACTS` instead.

**The walk** (`cleanup/projects/walk.rs`):

- **Root.** The walk starts at the canonical `$HOME`, stays on its device, and never follows a link: it reads the
  type with `DirEntry::file_type`, which does not follow links.
- **Network home.** If the home file system is NFS, SMB/CIFS or FUSE (other than `fuseblk`), the walk is skipped
  and a note is pushed: `caches.failed.push(($HOME, Error::Projects(projects::Error::NetworkHome)))`. The check
  reads `rustix::fs::statfs` `f_type`:
  - NFS `0x6969`
  - SMB2 `0xFE534D42`
  - CIFS `0xFF534D42`
  - FUSE `0x65735546`

  `fuseblk` has the same magic as FUSE, so `fuseblk` is told apart by its `/proc/self/mountinfo` type.
- **Candidates.** Each directory entry is checked as a candidate (its name is in `ARTIFACTS`, then `kind_of`)
  **before** the skip rules. A candidate is never entered.
- **Never entered.**
  - a hidden directory (its name starts with `.`) at any depth, which covers `.git`, `.cache`, `.local` and
    `.config`;
  - `node_modules`;
  - any directory holding `pyvenv.cfg` or `conda-meta`, so a virtualenv by another name (`venv/`, `env/`,
    `~/miniconda3`) does not flood the found cap with its `__pycache__`;
  - a directory on another device, which covers NFS, FUSE and sshfs mounts under `$HOME`;
  - a Herdr root the caches loop already scanned with its own deadline, compared as canonical paths;
  - the paths in one sorted const table, `SKIP_TOP`, resolved against `Dirs`: everything in `Dirs::protected()`,
    plus `~/snap`, `~/go`, `~/Android`, `~/.var`, `$CARGO_HOME`, `$RUSTUP_HOME`, and `$GOPATH` when set.
- **Repositories.** The walk keeps a stack of open repository tops. A directory holding `.git` (a file or a
  directory) pushes itself. Each candidate records its nearest top, or none.
- **`$HOME` as a repository.** A dotfiles repository at `~/.git` often ignores `*`, so every artifact would read as
  ignored and untracked. A top that is `$HOME` or holds it does not count as a repository, in both the walk and
  `remove_cache`. Artifacts under it are judged as outside a repository.
- **Bounds.**
  - `MAX_DEPTH` 12 from `$HOME`, `MAX_DIRECTORIES` 300,000 and `MAX_FOUND` 4,096.
  - One `HOME_DEADLINE` of 120 s covers the walk, the git checks and the sizing. After it, sizes are `AtLeast` and
    `$HOME` is pushed to `caches.incomplete`.
  - Cancellation is checked before each directory and each git batch.
- **Progress.** `Step { phase: Phase::Caches, done, total }` continues after the Herdr roots:
  `total = herdr_roots + top-level children of $HOME`, and `done` counts finished top-level children. No new `Phase`.
- **Validation.**
  - In-repo candidates are grouped by repository top. `caches::git_allows(top, relatives)` is reused unchanged, in
    batches of 256.
  - Outside a repository a candidate needs `kind.outside_repo()` and its marker.
- **Busy projects.** `home::procs::processes` already lists every process's working directory. A candidate whose
  project root holds one gets `busy: true`. The project root is the repository top, or else the marker's parent.
  `procs` becomes `pub(in crate::cleanup)` (P1.T2).

**`Cache` struct** (`cleanup/caches.rs:43`, P1.T2) gains three fields:

- `outside_repo: bool`; when true, `root` is the marker's parent;
- `busy: bool`;
- `walked: bool`, true when found by the `$HOME` walk rather than in a Herdr checkout.

`scan_root` sets `outside_repo` and `walked` to false for Herdr roots, and sets `busy` from the same process list once
P2.T2 lands. Until then `busy` is false.

**Removal** (`cleanup/remove/local.rs::remove_cache`, P2.T3). The existing order is kept, and the git step changes:

- Find the nearest `.git` ancestor again, walking up at most to `$HOME` (or `/` for a Herdr root outside it). A top
  that is `$HOME` or holds it does not count.
- If one is found: `git_allows` must allow the path, as today. Otherwise the result is `Changed::GitKeeps`.
- If none is found: the scan must have said `outside_repo` and `kind.outside_repo()` must hold. Otherwise the result
  is `Changed::MarkerGone`.
- `kind_of` must still give the scanned kind, as today.

**Tick, AI and phone rules** (P1.T2, before any new kind can be offered). There are two helpers:

- `Cache::phone_ok(&self) -> bool` returns `kind.ticked() && !outside_repo`.
- `Cache::safe(&self) -> bool` returns `phone_ok() && !walked && !busy`.

For today's Herdr caches (old kinds, in a repository, not walked) `phone_ok` is always true, so the phone flow does
not change for them. `busy` is left out of the phone rule on purpose: the phone sees the line unticked and may still
pick it, as with a Herdr pane open in the checkout today.

- `pick.rs::ticked_by_default`: `Target::Cache(c) => !open && c.safe()`.
- `ai_pick.rs::is_safe_auto`:
  - `Target::Cache(c) => c.safe()`.
  - `Target::System(e) => !matches!(e, Entry::Sweep { .. })`. The AI never picks logs, crash reports, core dumps or
    the snapd cache.
  - `Target::Home(e)` keeps `e.ticked`.
- `phone/lines.rs::from_phone`:
  - `Target::Cache(c) => c.phone_ok()`.
  - `Target::Home(e) => e.kind != ItemKind::SnapUserData`.

**Overview.** `CacheLine` gains `#[serde(default, skip_serializing_if = "std::ops::Not::not")] outside_repo: bool`.
The CLI prints `, not in a Git repository` after the size.

### Home rows (P3)

In `cleanup/home/table.rs` and `cleanup/home/dirs.rs`:

- `Base` gains `Rustup` (`$RUSTUP_HOME` or `~/.rustup`), `State` (`$XDG_STATE_HOME` or `~/.local/state`) and
  `VarTmp` (`/var/tmp`). The list stays keep-sorted.
- `Dirs` gains the sorted fields `rustup`, `state` and `var_tmp`.
- `protected()` adds the same three paths. Its array length is in the return type, so tests compare against the
  function's own list, never a literal.
- A new home group, `Logs`, goes after "Trash and old temp files" in `HOME_GROUPS`.
- `Running` guards are consts, like `CARGO` (`table.rs:110`):
  - pnpm: `pnpm`, `pnpm.cjs`
  - uv: `uv`
  - poetry: `poetry`
  - composer: `composer`
  - ccache: `ccache`
  - sccache: `sccache`
  - Playwright: `Contains("ms-playwright")`
  - Cypress: `Cypress`
  - toolchains: `cargo`, `rustc`, `rustup`

New `Find` variants (declared with empty arms in P1.T2, filled in P3), each in its own module to keep `find.rs` (462
lines) small:

- **`Find::Toolchains`** (`cleanup/home/rustup.rs`): offer-time filter.
  - Reads `$RUSTUP_HOME/settings.toml` with `toml`, at most 64 KiB.
  - Lists `toolchains/*` directories that are not `default_toolchain` and not any value under `[overrides]`.
  - A missing, oversized or unparsable file offers nothing. It fails closed.
  - Entries get `Scope::Toolchain`.
- **`Find::Snap(SnapFind)`** (`cleanup/home/snaps.rs`). `SNAP_MOUNT_DIRS: [&str; 2] = ["/snap", "/var/lib/snapd/snap"]`
  is looked up under a test root, as `system::under` does.
  - `Caches` lists `~/snap/NAME/common/.cache`, and `~/snap/NAME/REV/.cache` when `REV` is mounted.
  - `OldRevisions` lists `~/snap/NAME/REV` when all of these hold:
    - `system::valid_snap(NAME)` and `system::valid_revision(REV)` hold;
    - a mount directory has `NAME/`;
    - it has no `NAME/REV`;
    - `REV` is not the target of `~/snap/NAME/current`.

    Entries get `Scope::OldRevision`.
- **`Find::MountTrash`** (`cleanup/home/mounts.rs`).
  - Parses `/proc/self/mountinfo`, at most 4 MiB, decoding the `\040` escapes. `read_mountinfo` moves here from
    `cleanup/remove/home.rs`, and that file imports it.
  - For each mount of a local type (`ext2`, `ext3`, `ext4`, `xfs`, `btrfs`, `vfat`, `exfat`, `ntfs3`, `fuseblk`,
    `f2fs`) other than the home mount, offers `M/.Trash-$UID` and `M/.Trash/$UID`. The XDG Trash covers the home
    mount.
  - Each entry is resolved with root `M` and `may_hold_home = true`, so a trash on `/` is allowed. `protected` still
    refuses an entry that holds home.
  - At most 64 mounts. Entries get `Scope::Trash`.

New `Scope` variants (P1.T2 declares them, sized like `Whole`):

- **`Scope::OldRevision`**: before removal, `cleanup/remove/home/precheck.rs` checks the revision is still not
  mounted. Otherwise the result is `Changed::SnapActive` (it exists).
- **`Scope::Toolchain`**: the same precheck file reads `settings.toml` again. If the toolchain is now the default or
  an override, the result is a new **`Changed::InUse`** ("it is now the default toolchain"), kept sorted in
  `remove.rs`. `remove/home.rs` gains one call, `precheck::check(entry)?`, before it opens
  the root.

`ItemKind`s and groups:

- `ItemKind::UserLog` maps to `FreedGroup::Logs`.
- `ItemKind::SnapUserData` maps to `AppCaches`.
- `size_bound` treats both like `AppCache`: an exact size is an upper bound.

**Deadline.** The home groups share one 60 s `DEADLINE` (`cleanup/home.rs:44`), sizing included. The pnpm store,
Playwright and toolchains add large trees. `DEADLINE` goes to 90 s. Past it, sizes stay `AtLeast`, as today (open
question 10).

### Root parts (P4)

`cleanup/system.rs` gains four `Part`s, appended after `Journal` in `Part::ALL`, which is their run order:
`RotatedLogs`, `CrashReports`, `Coredumps` and `SnapdCache`.

- Each needs `[PKEXEC, FIND]`, with `pub(super) const FIND: &str = "/usr/bin/find";`.
- Each offers **one** aggregate entry: `Entry::Sweep { part: Part, files: usize, size: Option<CacheSize> }`.
- `Entry::name()` is empty, and the drawer titles it by part.

Previews live in a new `cleanup/system/sweep.rs`, because `system.rs` is 728 lines. They run **no program**: each
takes `root: &Path` and only calls `read_dir` and `symlink_metadata`, using the existing `under(root, ..)` pattern.

- **`rotated_logs(root)`** walks `/var/log`:
  - depth 3 or less, the same device, never a link;
  - `/var/log/journal` and everything under it skipped (the journal part owns it);
  - regular files where `rotated_name(name)` holds and the **mtime** is over 60 minutes old. This is mtime only,
    unlike the home groups' `max(mtime, ctime)`, because `find -mmin` reads mtime and the preview must offer
    exactly what the helper deletes;
  - an unreadable directory makes the size `AtLeast`.
- **`rotated_name`** is true for:
  - `NAME.N`, `NAME.N.gz`, `NAME.N.xz`, `NAME.N.zst` and `NAME.N.bz2`, with N of 1 to 3 digits;
  - `NAME.old`;
  - `NAME-YYYYMMDD` and `NAME-YYYYMMDD.gz`.

  Bounding N keeps numbered data files such as MySQL binlogs out.
- **`crash_reports(root)`**: `/var/crash`, depth 1, `*.crash`, `*.upload` and `*.uploaded`.
- **`coredumps(root)`**: `/var/lib/systemd/coredump`, depth 1, `core.*`.
- **`snapd_cache(root)`**: offered when the directory exists. Its size is `None`, because the directory is 0700
  root. It counts as unknown, so the total is `at_least`.
- No entry is offered when the directory is missing, is a link, or is not owned by uid 0. The owner check takes the
  expected uid as an argument, so tests can pass their own.

**Helper V4** (`cleanup/polkit.rs`, P4.T2):

- `HELPER_VERSION` becomes `"# OFA-CLEANUP-HELPER-V4"`. `stale_helper_installed` (`:274`) then makes the next run
  reinstall over V3, as it does today.
- `policy_xml`'s `<description>` mentions logs, crash reports and core dumps.
- The new flags take **no argument**. Every path and pattern is fixed in the script.
- Before each op, the helper checks `[ -d DIR ] && [ ! -L DIR ] && [ "$(/usr/bin/stat -c %u DIR)" = 0 ]`. If that
  fails, it skips the op and sets `rc=3`. The helper keeps one `rc` for the whole batch, so rc 3 has **no special
  meaning** on the Rust side.
- The Rust side runs the same link and owner check before the batch (`prepare_sweeps` in
  `remove/system/sweep.rs`). A part that fails it is dropped from the batch with `Changed::Gone`.
- After the batch, each sweep's verdict comes from `finish_batch` (`remove/system/batch.rs`): an early halt
  (cancelled, not authorized) gives that `Stayed`; otherwise freed is measured by a second preview (see below).
  Because rc is one status for the whole batch (`find` exits 1 over one unreadable file after deleting the rest),
  a batch error is not taken as the sweep's own: the second preview runs then too, and a measured drop is reported
  as freed; no measurable drop (including what only root can read) keeps the batch's `Stayed`. The journal is read
  again the same way (fix R7). rc 3 is never mapped to `Changed::Gone`.
- The ops:

  ```
  --rotated-logs   /usr/bin/find /var/log -xdev -maxdepth 3 ! -path '/var/log/journal' ! -path '/var/log/journal/*' -type f -mmin +60 ( ROTATED ) -delete
  --crash-reports  /usr/bin/find /var/crash -xdev -mindepth 1 -maxdepth 1 -type f ( -name '*.crash' -o -name '*.upload' -o -name '*.uploaded' ) -delete
  --coredumps      /usr/bin/find /var/lib/systemd/coredump -xdev -mindepth 1 -maxdepth 1 -type f -name 'core.*' -delete
  --snapd-cache    /usr/bin/find /var/lib/snapd/cache -xdev -mindepth 1 -maxdepth 1 -type f -delete
  ```

  Parentheses are escaped in the script.
- **Do not use `-prune` with `-delete`.** `-delete` turns on `-depth`, and under `-depth` `-prune` has no effect.
  The journal is excluded with `! -path` tests, which hold whatever the order.
- `find` without `-L` never follows a link, and `-type f` never deletes a directory.
- `ROTATED` is the regex group
  `-regextype posix-extended -regex '.*\.([0-9]{1,3}(\.(gz|xz|zst|bz2))?|old)' -o -regex '.*-[0-9]{8}(\.gz)?'`.
- Each op's expression comes from one pure function, `sweep_find_args(part: Part, dir: &str) -> Option<Vec<String>>`
  in `cleanup/system/sweep.rs`, ending in `-delete`. Every path in it, the journal exclusion included
  (`! -path "{dir}/journal" ! -path "{dir}/journal/*"`), is built from `dir`, so a test on a tempdir proves the same
  expression the helper runs.
  - The script line for each op is `sweep_find_args(part, FIXED_DIR)`, with each token single-quoted (`'` becomes
    `'\''`) and joined by spaces after `/usr/bin/find`. `HELPER_SCRIPT` becomes a `LazyLock<String>` built once.
  - `helper_script()` and `inline_batch_script()` keep returning `&'static str`, through the `LazyLock`.
  - A test asserts the script contains each generated line verbatim.
- `batch_args` changes from four positional bools to:

  ```rust
  pub(crate) struct Ops<'a> {
      pub(crate) apt_clean: bool,
      pub(crate) journal: bool,
      pub(crate) packages: &'a [String],
      pub(crate) snaps: &'a [(&'a str, &'a str)],
      pub(crate) sweeps: &'a [Part],
  }
  pub(crate) fn batch_args(ops: &Ops<'_>) -> Option<Vec<String>>
  ```

  - The callers to update are `remembered_command_lines` (`:179`), `remove/system.rs::batch_flags` (`:629`) and the
    `cleanup/tests/polkit.rs` cases.
  - A part in `sweeps` that is not one of the four gives `None`.
- `remembered_command_lines` stays as it is, so the new flags always ask for the password. A test asserts that no
  remembered line contains a sweep flag.
- **A sweep-only batch never takes the single-program path.** `single_program_args` (`remove/system.rs:648`) returns
  `None` whenever `batch.sweeps` is not empty. A sweep always runs inside the helper script, where the directory
  checks are.
- `prompts_for` is unchanged. The new parts join the one combined batch, so there is still at most one prompt.

**Measuring what was freed** (`cleanup/remove/system/sweep.rs`, new): the preview runs again afterwards, and freed is
`before - after`, with the bound rules of `apt_freed` (`remove/system.rs:894`). The batch-wide verdict rules are under
"Helper V4" above. The snapd cache cannot be read, so it
reports `AtLeast(0)`. The report's disk-space line (`report.rs`, `RunSpace`) still shows the real change.

### Line caps

The overview caps each group's lines: 50 for caches, and 25 for the shared `home` group and for `system`
(`overview.rs:20`). The phone keeps the same caps per group. More rows (per snap, per flatpak app, per toolchain,
per project) would push small groups such as Logs out of the CLI and phone lists. So (P1.T4):

- `overview::{caches, home, system}` sort lines by size, largest first, before capping. For `system`, one-entry parts
  come first, then the per-package and per-snap lists.
- `phone/lines.rs` caps each `FreedGroup` separately, after the same size sort. The `home` overview group spans
  several `FreedGroup`s, so Logs keeps its own lines.
- The drawer order does not change.

### Wire, protocol and compatibility

- `PROTOCOL_VERSION` goes from 7 to 8. Its doc comment gains the line
  `8: cleanup kinds, groups, system parts and outside_repo for the wider scan`. A v7 `ofa` reading a v8 report can
  fail to decode a new kind. `docs/cli.md:330-333` describes this case for v4/v5; add the v7/v8 sentence.
- `Group` (`report.rs:21`) gains `Logs` in the `groups!` list, after `TempFiles` and before `IdeCaches`, the order a
  report shows.
- New test: no own group's snake_case name equals any `SystemPart` name, since the untagged variant would decode the
  wrong one.
- Older phone apps:
  - `group` and `kind` are opaque strings, with a fallback colour and label.
  - Lines that are not phone-safe are sent `phone: false`, which every version honours (`picked`,
    `phone/lines.rs:85`).
  - Android labels and a colour for `logs` (P5.T2) are polish, not needed for correctness.
- `Phase` is unchanged.

### Command line, docs and skill (P5.T1)

- `control/client/cleanup/text.rs`:
  - `named()` (`:62`) gains the new kinds: `log`, `snap data`, `rotated system logs`, `crash reports`, `core dumps`,
    `snapd download cache`.
  - The system part names (`:223`) grow.
  - `cache()` prints `, not in a Git repository`.
  - P1.T2 adds these arms with final text, so later tasks do not edit this file. P5.T1 only adds tests and the
    `outside_repo` text.
- `docs/cli.md`:
  - `:152` names project artifacts across the home folder, dev tool caches, logs and snap leftovers.
  - `:153`: the group list gains `logs`, and the part lists (in two places) gain `rotated_logs`, `crash_reports`,
    `coredumps` and `snapd_cache`.
  - `:153` also gets a sentence on `outside_repo` and the new cache kinds.
  - `:330-333` gets the v7/v8 decode note.
- `skills/ofa-browser/SKILL.md`:
  - In the `description` (`:3`) and table row `:230`, "(merged worktrees, build caches, Docker)" becomes
    "(merged worktrees, build caches and project artifacts, dev tool caches, logs, snap leftovers, Docker)".
  - Keep the `name`.

### i18n (P1.T3)

Every new drawer string uses `tr()`/`trf()`, and each gets a Vietnamese row in `i18n/vi/window.tsv`, where the
cleanup rows are (for example `:430`, `:442`). Never put them in `integrations.tsv`, which the dispatch-hub work
edits. `just check-i18n` (part of `just ci`, `justfile:212`) gates them. P1.T3 adds every string, so P2-P4 never
edit the TSV.

| English | Vietnamese |
|---|---|
| Logs | Nhật ký |
| Python environment: may hold packages you installed by hand | Môi trường Python: có thể chứa gói bạn tự cài |
| Not in a Git repository | Không nằm trong kho Git |
| Not in a Herdr workspace | Không nằm trong workspace Herdr |
| It is now the default toolchain | Giờ nó là toolchain mặc định |
| A program is working in this project | Có chương trình đang chạy trong dự án này |
| Build output (ignored by Git) | Kết quả build (Git bỏ qua) |
| Not the default toolchain; a project may pin it | Không phải toolchain mặc định; có thể dự án đang ghim nó |
| Installed packages keep their files | Các gói đã cài vẫn giữ file của chúng |
| Downloaded again when tests need them | Sẽ tải lại khi test cần |
| Data of a revision no longer installed | Dữ liệu của bản không còn cài |
| Everything you moved to the Trash there | Mọi thứ bạn đã chuyển vào Thùng rác ở đó |
| Rotated system logs | Nhật ký hệ thống đã xoay vòng |
| Old compressed and numbered log files; current logs stay | File nhật ký cũ đã nén và đánh số; nhật ký hiện tại vẫn giữ |
| Crash reports | Báo cáo lỗi ứng dụng |
| Core dumps | Bản kết xuất lõi (core dump) |
| Snap download cache | Bộ đệm tải về của snap |
| Only snapd can read it | Chỉ snapd đọc được |

Row names (`pnpm store`, `uv`, `Playwright browsers`, `state logs`, …) are product or path names and stay
untranslated, like the existing `cargo registry cache`.

## Stop running Docker containers no longer in use (PD)

Added 2026-12-22 from the user's request ("them tinh nang stop cac docker khong con dung den"). Status: plan
reviewed 2026-12-22 (1 round, blockers fixed); user said run it.

User decisions (2026-12-21):

- Criteria, all four: (a) an orphaned compose project; (b) idle for N hours, measured across scans; (c) running for
  more than N days; (d) created for an OFA task that has ended. (a) here means a project folder that is gone; the
  merged-worktree form was dropped in review (see "Units and criteria").
- Action: `docker stop` only. Never `rm`, never a volume. The next scan offers the stopped container through the
  existing stopped-container row.
- Ticked by default: (a) only. (b), (c) and (d) start unticked.
- Confirm on the computer only. The phone sees the rows but cannot tick them.
- Fold this into this plan as a phase after P1.

Linux only, like the rest of this plan. The running listing, the samples and the stop are
`cfg(target_os = "linux")`: `endpoint()` calls `/var/run/docker.sock` local on any Unix, and the samples need
`/proc`. On other platforms the Docker group shows no running rows.

`cfg` honesty, item by item:

- The types (`Inspected`, `Unit`, `Why`, `RunningPolicy`, the sample types, `Target::Running`, the wire lines) exist
  on every platform, so the report, wire, drawer and CLI code has no `cfg`.
- Only the running listing step in `docker::scan_with`, the clock call (`activity::awake`) and, in PD.T3, the call
  that reads the counters are behind `cfg(target_os = "linux")`. The counter readers take the `/proc` and cgroup roots
  as parameters, so their tests run on every Unix. The folder walk needs `st_dev`, so off Unix nothing is orphaned.
  Off Linux `DockerItems.running` stays empty and nothing is offered.
- The `Remover` arm for `Target::Running` returns `Reason::Unsupported` off Linux.
- `just lint-linux` and `just lint-windows` check the gates. macOS is never linted from this machine; say so in the
  PR.

### Machine facts (2026-12-22)

- Docker 29.2.1. The context endpoint is `unix:///var/run/docker.sock`, which is `Local`.
- 23 containers run, and none has a `com.docker.compose.project` label. So (a) and (d) match nothing here today.
- Without exclusions, (b) and (c) would match these:
  - stdio MCP servers (`grafana/mcp-grafana`, started by `docker run --rm -i`): `OpenStdin` and `AutoRemove` are true,
    CPU is 0.00 %, uptime is up to 2 days, and a live client process holds stdin;
  - testcontainers (`org.testcontainers=true`, the Ryuk `reaper_*` containers);
  - a `pgbouncer` container with `AutoRemove` false.
- The user can read `/proc/<State.Pid>/net/dev` of a root-owned container. `/proc/<pid>/cgroup` holds
  `0::/system.slice/docker-<full id>.scope` (cgroup v2). The user can read `usage_usec` in that cgroup's `cpu.stat`.
- `docker stop --help` lists `-t, --timeout int` and `-s, --signal`. There is no dry run. The plan passes neither:
  the daemon's default (the container's `StopTimeout`, else 10 s) applies.
- `docker container inspect <64 zeros>` exits 1 with `Error response from daemon: No such container: 000…0` on
  stderr. `process::complaint` keeps it whole (one line, under `MAX_COMPLAINT`). Only that text means "gone".
- `container ls --format '{{.Label "x"}}'` prints an empty field for a missing label, so a label-less container
  reads the same as one with an empty label. Both mean "not set".
- `docker stats --no-stream` rounds `NetIO` (`3.29MB / 116kB`). That is too coarse for deltas, so this plan does not
  use it.
- `rustix` is built without its `time` feature (`Cargo.toml:86`).
- `ledger::Store::open_read` opens the ledger read-only (`query_only`). `Store::roots`, `Store::tasks_of_root`,
  `Task.worktree` and `Task.state` are `pub(crate)`. Finished roots are pruned after 90 days (`ledger/tasks.rs:37`).
- `PROTOCOL_VERSION` is 9 in the working tree: 8 is P1.T2, 9 the dispatch hub's P3.T1 (both uncommitted). PD.T3
  takes the current value + 1 when it lands, likely 10.

### Deviations from the request

Each one narrows a criterion and none widens one. Open questions 12-16 and 23 let the user overrule them.

- **`--rm` containers are never offered.** `docker stop` on an `AutoRemove` container deletes it and its anonymous
  volumes. That would break "never rm, never volumes" and "offered as stopped by the next scan". This also covers
  OFA's own `ofa-check-*` sandbox (`devcontainer.rs:52-55`) and the MCP servers above.
- **testcontainers are never offered** (`org.testcontainers=true`). Their reaper owns them, and stopping one breaks
  a test run in progress.
- **Swarm tasks are never offered** (the label `com.docker.swarm.task.id` is set). The swarm restarts a stopped
  task at once, so a stop does nothing useful.
- **(a) never counts a merged worktree.** Only a folder that is gone counts. Judging "merged" again before the stop
  needed the worktree code's `Job` and a fresh probe; review dropped it as too much coupling for one row.
- **(b) and (c) skip containers with stdin open** (`Config.OpenStdin`). A client may be attached, such as a stdio MCP
  server or a `docker run -it` shell, and its CPU stays near zero while it waits for input.
- **(b) and (c) skip the restart policies `always` and `unless-stopped`.** Those are services the user wants up, such
  as Portainer-like dashboards or a local registry. (a) and (d) still apply to them.
- **(a) by a missing folder counts only under `$HOME`.** A `working_dir` elsewhere may be an unmounted disk or a
  path seen from inside a devcontainer, where a missing folder proves nothing. Open question 23.
- **A plain `docker run` container has no link to a task.** (d) matches only a compose `working_dir` inside a task
  worktree. A label for the rest is open question 16.

### Units and criteria

A **unit** is one compose project, keyed by `com.docker.compose.project` plus
`com.docker.compose.project.working_dir`, or one container without a project. The drawer shows one row per unit
(open question 17). Each criterion that holds adds a `Why`:

| Why | Holds when | Ticked by default |
|---|---|---|
| `Orphaned` | (a) below | yes, unless a pane is open in `working_dir` or its nearest existing folder is in a Git work tree |
| `TaskEnded` | (d) below | no |
| `Idle` | (b) below, for every container of the unit | no |
| `LongRunning` | (c): `now - State.StartedAt` of the unit's youngest container is at least `docker_max_uptime_days` | no |

A unit is offered when at least one `Why` holds and no container in it is excluded. The reasons show in the table's
order, which is not keep-sorted.

**(a) Orphaned.** The `working_dir` label is an absolute path without `..`, lexically under `$HOME` and not under
`/media`, `/mnt` or `/run/media`. Walk it one component at a time, starting at `$HOME`, with `symlink_metadata`:

- `$HOME` itself is taken as it is (it may be a link, such as `/home -> /data/home`); every component below it is
  checked.
- A component that is a symlink: not orphaned. A link may point at an unmounted disk or a moved project.
- A component that exists and is not a directory (`ENOTDIR` on the next one): not orphaned.
- Any error but `ENOENT` (`EACCES`, `EIO`): not orphaned.
- The first `ENOENT` ends the walk. The last component that existed is the nearest existing ancestor. It must have
  the same `st_dev` as `$HOME`. A mount still mounted there has another `st_dev`, so this check covers it and no
  `/proc/self/mountinfo` read is needed.
- No `ENOENT` at all (the folder exists): not orphaned.

When the nearest existing ancestor is inside a Git work tree (a `.git` entry in it or one of its ancestors up to
`$HOME`, found by `symlink_metadata`, no `git` process), the `Why` is `Orphaned { in_work_tree: true }` and the row
starts **unticked**: switching a branch can remove a folder that comes back on the next switch.

The confirm card lists each ticked unit's name and its missing path, not only a count of containers.

"Unknown" is never "orphaned". Known limit: a user mount under `$HOME` (an sshfs or a second disk mounted at
`~/work`) that is unmounted leaves its mount point as an empty folder on `$HOME`'s device; the walk then sees the
project folder as gone. The `st_dev` check catches a mount that is still mounted; one already unmounted cannot be
told apart. Open question 24 covers a project folder that was renamed or moved.

"Inside" compares path components (`Path::starts_with` on absolute, lexically normalised paths), never string
prefixes, so `/w/app-2` is not inside `/w/app`.

**(d) TaskEnded.** The scan thread opens the ledger with `Store::open_read`. Nothing under `ledger/**` is edited. Up
to 200 roots (`Store::roots`) and their tasks (`tasks_of_root`) give two sets of worktree paths: those of terminal
tasks and those of active tasks. Only tasks on this machine count (`Task.host` is `None`); a task on an SSH host
names a path on that host. A worktree path that is not absolute, or that is `$HOME` or one of its ancestors, is
ignored, so a task recorded on `$HOME` never makes every stack in it "ended". Without `$HOME` no task counts as
terminal. The active set is filtered the same way except for the `$HOME` rule; keeping more active paths only
narrows (d). (d) holds when `working_dir` is inside a terminal task's worktree and inside no active task's
worktree. With no ledger, an unreadable one, or a newer schema, (d) never holds. A root pruned after
90 days drops out. Its worktree is usually gone by then, and (a) catches that.

**(b) Idle.** It needs samples from earlier scans (see "Activity samples"). It holds when, for every container of
the unit:

- at least two samples share the container's key;
- between each pair of samples since `quiet_since`, CPU stayed below 0.5 % of one core on average, and network
  traffic (rx plus tx on every interface but `lo`) stayed below 64 KiB per hour;
- the awake time since `quiet_since` is at least `docker_idle_hours`.

The first scan that sees a container never offers (b). Activity is unknown, and (b) never holds, when the counters
cannot be read, when `NetworkMode` is `host` or `container:*`, under cgroup v1, or when the PID's cgroup path does not
hold the full container id.

**Exclusions for every criterion:** `AutoRemove`; the label `org.testcontainers=true`; the label `ofa.keep=true`; the
label `com.docker.swarm.task.id`; a container name or compose project name listed in `[cleanup] docker_keep`. One
excluded container excludes its whole unit. The labels come from the `container ls` listing, so an inspect that
fails can never hide one. Docker cannot add a label to an existing container, so `ofa.keep` takes effect only on
the next `docker run` or `compose up`; `docker_keep` is the way to keep a container that already runs.

**Exclusions for (b) and (c) only:** `Config.OpenStdin`; the restart policy `always` or `unless-stopped`.

### Activity samples

`cleanup/docker/activity.rs` keeps them.

- **Read.** For each running container, `/proc/<State.Pid>/cgroup` must name a cgroup v2 path that contains the full
  64-hex id. This guards against PID reuse, and against a rootless daemon in another PID namespace. Then read
  `usage_usec` from `cpu.stat` under `/sys/fs/cgroup<path>`, and sum the rx and tx bytes of every interface but `lo`
  in `/proc/<pid>/net/dev`. Then read `/proc/<pid>/cgroup` again: when it changed, the PID was reused while the
  counters were read, and the sample is unknown. The `/proc` and `/sys/fs/cgroup` roots are parameters of the read,
  so tests use a fake tree.
- **Key.** The full id and `State.StartedAt`. A restart or a recreate starts a new baseline. There is no boot id: a
  reboot restarts the monotonic clock, and a sample whose monotonic time is lower than the stored one resets the
  key, as a counter that goes backwards does.
- **Time.** Awake time is `CLOCK_MONOTONIC`, which stops during suspend
  (`rustix::time::clock_gettime(ClockId::Monotonic)`, Linux only). PD.T2 adds rustix's `time` feature in
  `crates/ofa/Cargo.toml` (`rustix = { workspace = true, features = ["time"] }` under `cfg(unix)`), not in the root
  `Cargo.toml`. The version does not change, so `Cargo.lock` does not either. A night of suspend never counts as
  idle. Wall time is kept for display only.
- **Update.** Each key keeps `quiet_since` and its last sample. When the rate since the last sample is above either
  threshold, `quiet_since` becomes this sample. A counter or a monotonic time that goes backwards resets the key.
- **File.** `preferences::state_dir()/cleanup-docker-activity.json`, shaped `{"version":1,"entries":[…]}`. The path
  is a parameter of the load and the save.
  - It holds at most 512 entries, for running containers only. Entries of other containers are dropped.
  - A file over 256 KiB, or one with a bad shape, is not read. The scan starts fresh, so nothing is idle yet.
  - It is read with `state_file::read(path, limit)` and written with `state_file::write` (a temporary file, then
    `persist`), after a scan that was not cancelled. The state directory is the user's own; the save sets mode 0600
    on the file before the rename, and a test checks it.
  - A failed save never fails the scan. It is logged, and the next scan starts from the old file or fresh.
  - When two windows scan at once, the last writer wins. A lost update only makes `quiet_since` younger, which delays
    an offer and never hastens one.

**Contract change.** "The scan only reads" (Goal and scope) gains one exception. The scan writes this one file in
OFA's own state directory. Every Docker command stays read-only, and a test proves it. PD.T3 updates the doc
comments that state the old contract: `cleanup.rs:1-7` and `scan()` in `scan.rs` (near `:196`, "Nothing it runs
writes").

### Docker commands

Pure functions in the new `cleanup/docker/running.rs`, each pinned with `--host` like `pinned` (`docker.rs:232`):

- `running_args(host)`: `container ls --no-trunc --filter status=running --filter status=restarting --filter
  status=paused --format LS_TEMPLATE`, like `containers_args`. Paused and restarting members are listed so their
  unit is seen whole; they inspect as not running, so the unit is dropped (fix D2). `LS_TEMPLATE` is one tab-separated line of `{{.ID}}`, `{{.Names}}` and
  `{{json (.Label "…")}}` for `com.docker.compose.project`, `com.docker.compose.project.working_dir`, `ofa.keep`,
  `org.testcontainers` and `com.docker.swarm.task.id`. Each label is a JSON string, so a tab or newline in a label
  cannot shift the fields. **Grouping and every label exclusion come from this listing only**, so they never depend
  on an inspect.
- `inspect_args(host, ids)`: `container inspect --format INSPECT_TEMPLATE` and at most 100 ids per call.
  `INSPECT_TEMPLATE` is one tab-separated line of `{{.Id}}`, `{{.State.Running}}`, `{{.State.StartedAt}}`,
  `{{.State.Pid}}`, `{{.HostConfig.AutoRemove}}`, `{{.HostConfig.RestartPolicy.Name}}`,
  `{{.HostConfig.NetworkMode}}`, `{{.Config.OpenStdin}}`, `{{.State.Paused}}` and `{{.State.Restarting}}`. Docker
  reports a paused container with `State.Running` true, so a paused or restarting one counts as not running (fix
  D9). `NetworkMode` stays although the review's list omitted
  it: (b) needs it to refuse `host` and `container:*` networking.
- Strict parsing. A listing line that does not read (a bad id, bad label JSON, a missing field) fails the whole
  running listing into `failed`, so a stack is never offered without one of its members. Ids pass the full 64-hex
  check. Names and the project label go through `pull_request::clean`; `working_dir` is kept as the daemon gave it
  (at most 4096 bytes), since the re-check filters by it and the drawer cleans it for display. More than `MAX_ITEMS`
  running containers fail the listing too, as a cut could split a stack.
- Containers come and go within seconds (the machine facts show some a few seconds old). A batch
  `container inspect` exits non-zero when one id is gone, and `listing()` then drops its output. So a failed batch
  is inspected again one id at a time, for at most 20 ids per scan, checking `stop()` (cancel) between calls. Only
  the complaint `No such container` means gone: that id leaves the listing. Any other failure, an id past the cap,
  or an inspect line that does not read leaves the id uninspected.
- **A unit with an uninspected member is dropped.** `DockerItems.running` holds complete units only, so PD.T3 cannot
  offer half a stack. A container that stopped between the listing and the inspect (`State.Running` false), or is
  paused or restarting, is uninspected too. `DockerItems.listed` keeps the id of every container listed and not
  proven gone, whole unit or not; `classify` keeps samples by those ids, and skips both judging and the save when
  the running listing failed (`listed` is `None`), so a daemon hiccup never wipes the idle history (fix D3).
- The stop is one new line in `destructive!` (`remove/local.rs:55`):
  `ContainerStop => |host, id| ["--host", host, "container", "stop", id]`. No `-t`: the daemon's default applies
  (the container's `StopTimeout`, which compose sets from `stop_grace_period`, else 10 s).
- The re-check before a stop lists again with `recheck_args(host, unit)`:
  `container ls --no-trunc --filter label=com.docker.compose.project=P
  --filter label=com.docker.compose.project.working_dir=W --filter status=running --filter status=restarting
  --filter status=paused --format LS_TEMPLATE`. A unit without a project lists by id instead
  (`--filter id=ID`). The ids it returns must equal the unit's ids as a set. PD.T1 writes these pure functions; PD.T4
  calls them.

Read-only proof (a test): after `--host HOST`, every word of `running_args`, `inspect_args` and `recheck_args` is
`container`, `ls`, `inspect`, `--no-trunc`, `--filter`, `status=running`, `status=restarting`, `status=paused`,
`--format`, one of the two templates, an id, or a `label=…`/`id=…` filter value. No argument is `stop`, `kill`,
`rm`, `start`, `restart`, `exec`, `run`, `prune`, `pause` or `update`.

The endpoint rules stay as they are:

- Docker Desktop on Linux resolves to `Remote` (`docker.rs:96-99`, `tests/docker_desktop.rs`). Nothing is offered,
  and the group keeps its note. Its containers run in a VM, so `/proc` would not see them anyway.
- Rootless: the socket in `XDG_RUNTIME_DIR` is `Local`. Whether `State.Pid` is a host PID under RootlessKit was not
  checked. When it is not, the cgroup-id guard makes (b) unknown. (a), (c) and (d) do not need the PID.

### Stopping

The new target is `Target::Running { host, unit }`, with
`RunningUnit { containers: Vec<RunningContainer>, project, why, working_dir }` and
`RunningContainer { id, name, sample, started_at }`. Only `Report::items` mints it, like every other target.

Just before the stop, `cleanup/remove/stop.rs` (called from `Remover`) checks the unit again:

1. `pin(host)` (`remove/local.rs:385`). If Docker now resolves elsewhere: `Changed::Endpoint`.
2. List again with `recheck_args` (statuses running, restarting and paused), read again after `RELIST` like the
   other listings. The ids must equal the unit's ids as a set: a member gone or stopped gives
   `Changed::NoLongerRunning`, a new member gives `Changed::NoLongerUnused`. Inspect those ids again: each must still
   run with the same `StartedAt`, else `Changed::NoLongerRunning`. An inspect that fails for any reason but
   `No such container` refuses the unit.
3. Read the exclusions again: the labels from that listing (`ofa.keep`, testcontainers, swarm) and `AutoRemove`
   from the inspect. The keep list is the one the scan used. When the row holds `Idle` or `LongRunning`, the restart
   policy and `OpenStdin` from the inspect must still allow it.
4. **Every** `Why` the row showed must still hold, else `Changed::NoLongerUnused`:
   - `Orphaned`: walk the folder again, with the same rules.
   - `TaskEnded`: read the ledger again. The task is still terminal, and no active task has that worktree.
   - `Idle`: read the counters now, and the cgroup again after them. At least 60 s of monotonic time must have passed
     since the scan's sample, else the rate means nothing; the rate since that sample must still be under both
     thresholds. Under 60 s a row offered for `Idle` alone is refused; a row that also shows another reason (which is
     re-checked on its own) waives only the 60 s minimum, so a quick confirm of a default-ticked Orphaned+Idle row is
     not refused as "in use again". Past 60 s a busy rate refuses either way (fix D1).
   - `LongRunning`: the same `StartedAt` proves it.
5. Stop each container by id, newest first (reverse `StartedAt`, so an app stops before its database), with one
   `docker container stop ID` each. Check the run's cancel flag between containers; a cancel ends the unit. The first
   failure ends the unit too. The item fails with a typed `stop::Error::Partial { stopped, total, source }`, reached
   through `remove::Error` (`#[error(transparent)] Stop(#[from] stop::Error)`), whose text is "Stopped {} of {}
   containers"; `stopped` counts the stops that succeeded before the failure. The next scan shows those as stopped
   containers, and the rest as a smaller running unit.

`docker compose stop` is not used: an orphaned project has no compose file left, the compose plugin may be missing,
and an id is exact.

A stop frees nothing it can measure. `freed` returns `Freed::of(ItemKind::RunningContainer, None)`, like a stopped
container (`remove/local.rs:216`), so the report shows no "≥ 0 B" row. The drawer's result card
(`window/cleanup_drawer/report.rs`, beside "Freed {}" at `:240`) adds "Stopped {} containers", counted from
`Outcome.done`. A refused stop is listed under the existing "Not removed" heading with its reason. `RunSummary`
(the command line's view) does not change.

`Changed` gains two variants, kept sorted: `NoLongerRunning` ("It stopped, restarted or is gone") and
`NoLongerUnused` (the existing string "It is in use again"). `Changed::InUse` stays the toolchain's.

### Ticks, AI, phone and confirmation

| Rule | Where | A running unit |
|---|---|---|
| `ticked_by_default` | `window/cleanup_drawer/pick.rs:47` | ticked when `why` holds `Orphaned { in_work_tree: false }` and no pane is open in `working_dir` |
| `bulk_tickable` | `pick.rs:163` | false: the group checkbox never ticks a running unit |
| `is_safe_auto` | `cleanup/ai_pick.rs:44` | false |
| `from_phone` | `window/cleanup_drawer/phone/lines.rs:15` | false: the phone shows it with `phone: false` |
| confirm card | `window/cleanup_drawer/view.rs:308`, beside the `volume_chosen` note | "{} running containers will be stopped, not removed. Their data stays.", then one line per ticked unit: its name and, for `Orphaned`, the missing path |

AGENTS.md "Command Line" lets the phone confirm only user-level groups; Docker containers confirm on the computer.
A phone request that names a running unit's id is refused by the existing `picked` check (`phone/lines.rs:87`):
it returns only the ids the phone sent, and refuses the request when any of them is a `phone: false` line. A phone
run therefore never stops the units the drawer ticked by default.

### Drawer, wire and command line

- **Drawer** (`rows.rs`, `docker_items`). Running units come first in the Docker group, before images, so the line
  cap never hides a ticked row. The label is the project name with "(3 containers)", or the container name. The
  reason is "Running; " followed by each `Why`, joined by "; ". There is no size. `docker_items` gains an
  `open: &[PathBuf]` parameter (the panes' folders, as the cache rows get) and uses the existing
  `overview::inside` helper on canonical paths for the "pane open in `working_dir`" rule; a `working_dir` that does
  not canonicalise (it is gone) is compared lexically.
- **Wire.**
  - `ItemKind::RunningContainer` (`running_container`). `report.rs` `From<ItemKind>` maps it to `Group::Docker`.
    Its `size_bound` arm is the same as `Container`'s.
  - `DockerLine::Running { containers: usize, name: String, project: Option<String>, uptime_seconds: Option<u64>,
    why: Vec<RunningWhy> }`, where `RunningWhy` is `orphaned`, `task_ended`, `idle` or `long_running`. Running lines
    come first in `docker_lines`, under `MAX_LINES`.
  - `DockerLine` is a tagged enum, so an older `ofa` fails to decode a report with a running line. PD.T3 bumps
    `PROTOCOL_VERSION` to the current value + 1, read when it lands (9 today, so likely 10), and adds its own doc
    line (`10: running Docker containers in cleanup reports.`). It never edits an older version's line.
  - The phone treats `kind` and `group` as opaque strings, with a fallback (`CleanupVisuals.kt`). PD.T5 adds a label.
- **Command line** (`control/client/cleanup/text.rs`). `named()` gains `running container`. `docker_line` prints
  `running NAME (N containers; would be stopped, not removed: REASONS)`. No new command: stopping stays behind the
  drawer's confirmation (`docs/cli.md:300-306`).

### Config

A new `config/cleanup.rs` reads `[cleanup]` (fields sorted):

```toml
[cleanup]
docker_idle_hours = 24       # (b); at least 1
docker_keep = []             # container or compose project names never offered, e.g. ["portainer"]
docker_max_uptime_days = 14  # (c); at least 1
```

- A 0, or a keep name that fails `valid_name`, refuses the file, as `[tasks]` does (`config/tasks.rs`).
- `config.rs` (977 lines) gains only `mod cleanup;`, its `pub use`, one field in `Config` and one in `Settings`, the
  default and one assignment: about 7 lines, the same as `[tasks]` needed.
- `scan::Input` gains a `running: RunningPolicy` field with these values. `Input::new` sets the defaults, and one
  line after `Input::new` in `window/cleanup_drawer.rs:275` sets the config's. The scan thread never reads the config.
- `scan::scan_with` (`scan.rs:226`) calls `running::classify(&mut report, &input.running, paths, now)` after the
  Docker step, and saves the samples when not cancelled. `paths` holds the state file path, the ledger path and the
  `/proc` and `/sys/fs/cgroup` roots; `scan()` fills them from `preferences::state_dir()`, `ledger::path()`, `/proc`
  and `/sys/fs/cgroup`, and `scan_with` gains that one parameter. Its 3 test callers (`cleanup/tests/scan.rs:115`,
  `:172`, `:191`) pass temp paths, so the existing scan tests cover `classify` and the save. (`docker::scan_with` has
  2 test callers, in `tests/docker.rs` and `tests/docker_df.rs`, and keeps its signature.)

### i18n (PD.T3, rows in `i18n/vi/window.tsv`)

| English | Vietnamese |
|---|---|
| Running | Đang chạy |
| {} containers | {} container |
| Its project folder is gone | Thư mục dự án đã không còn |
| Its project folder is gone from a Git checkout | Thư mục dự án đã không còn trong một bản checkout Git |
| Stopped {} of {} containers | Đã dừng {} trên {} container |
| Its task has ended | Task của nó đã kết thúc |
| Idle for {} | Không hoạt động {} |
| Running for {} | Đã chạy {} |
| It stopped, restarted or is gone | Nó đã dừng, khởi động lại hoặc không còn |
| {} running containers will be stopped, not removed. Their data stays. | {} container đang chạy sẽ được dừng, không bị xoá. Dữ liệu vẫn còn. |
| Stopped | Đã dừng |

"It is in use again" already has a row (`reasons.rs:21`).

### Risks

- **Stopping a dev database or a service the user wants up.**
  - Only `Orphaned` starts ticked.
  - (b) and (c) never offer restart-policy services or containers with stdin open.
  - `ofa.keep=true` and `docker_keep` opt a container out.
  - The action is a stop. `docker start` brings the container back with its data. The next scan offers it as a
    stopped container, unticked (`pick.rs:52`).
  - A stopped container with restart policy `always` comes back when the Docker daemon restarts, such as after a
    reboot (Docker documents this; `unless-stopped` stays down). Docs (PD.T5) say so.
- **A stop that deletes.** `AutoRemove` containers are excluded at the scan and again before the stop. There is no
  `rm`, no `--volumes` and no `compose down`. A test pins the options of `ContainerStop` to `--host` only.
- **A wrong orphan** (an unmounted disk, a devcontainer path, a link, a branch switch, a permission error). Only
  `ENOENT` under `$HOME`, reached without a link, on `$HOME`'s device, counts. A gone folder in a Git work tree
  starts unticked. A user mount under `$HOME` that is already unmounted is a known limit (see (a)).
- **OFA smoke stacks.** A stack that an active task runs is in an active task's worktree, so (d) does not hold, and
  its `working_dir` exists, so (a) does not. The confirm card names every unit that will stop.
- **A wrong idle.** Suspend does not count. The first sighting never offers. Unknown counters are never idle. A
  restart resets the baseline. The re-check needs 60 s since the scan's sample.
- **Half a stack stopped.** One row per project. A unit with a member that did not inspect is not offered. A
  failure is reported with counts, and the rest shows in the next scan.
- **PID reuse.** The cgroup path must contain the full id, and is read again after the counters.
- **The scan writes.** One bounded file, mode 0600, in OFA's state directory. A bad file is dropped, never trusted. A
  failed save never fails the scan.
- **File-size limit.** `docker.rs` (606 lines) gains two `mod` lines and one listing step. `remove/local.rs` (582)
  gains one macro line and one arm. `config.rs` (977) gains about 7 lines, as `[tasks]` did. `window/cleanup_drawer.rs` (943) gains one
  line. `cleanup/tests/remove.rs` (814) gains one match arm. Logic and tests go in new files.

### Tests

| Test file | Covers |
|---|---|
| `cleanup/docker/running/tests.rs` and `running/tests/*.rs` (PD.T1) | the read-only args proof over `running_args`, `inspect_args` and `recheck_args`; listing parsing: a bad id, bad label JSON or a missing field fails the whole listing; a tab in a label stays inside its JSON string; inspect parsing: a field that does not read, `State.Running` false; units grouped by project and `working_dir` from the listing; a unit with an uninspected member dropped; the fallback stops at 20 ids and on cancel; only `No such container` removes an id; each exclusion (`AutoRemove`, testcontainers, `ofa.keep`, swarm, the keep list; `OpenStdin` and restart policy for (b) and (c) only; one member excludes its unit); orphan: `ENOENT` under `$HOME` yes; `EACCES`, a relative path, `..`, a path outside `$HOME`, another device, a file in the path, a symlink anywhere below `$HOME` (`home/link -> home/real`, `home/link/x` missing) no; `$HOME` itself a link still works; gone inside a Git work tree gives `in_work_tree`; (d) with terminal and active task worktrees, a remote host's task, a relative path, `$HOME` or `/` as a worktree, and with no ledger; (c) decided by the youngest container; reason order |
| `cleanup/tests/docker.rs` (PD.T1, existing; `fake_docker` at `:217`) | the fake `docker` answers the running listing (branching on `status=running` before the stopped listing) and the inspect; a failed running listing goes to `failed` and leaves the other lists; a batch inspect that fails falls back to one id at a time, a gone id is skipped and its unit kept when complete; `docker_df.rs`'s fake answers the running listing with nothing |
| `cleanup/docker/activity/tests.rs` (PD.T2) | a fake `/proc` and cgroup tree: CPU and network read, `lo` ignored; a cgroup without the full id, cgroup v1, or a cgroup that changed after the counters gives unknown; the first sample is never idle; quiet over two samples spanning `idle_hours` of monotonic time is idle; a wall-clock jump with no monotonic advance (suspend) is not; a busy sample resets `quiet_since`; a counter going backwards resets; a monotonic time going backwards (reboot) resets; a new `StartedAt` resets; the file round trip, the 512-entry cap, the 256 KiB refusal, bad JSON starting fresh, mode 0600, a save into an unwritable directory returns an error the caller can ignore |
| `cleanup/tests/running_wire.rs` (PD.T3) | serde of `DockerLine::Running` and `RunningWhy`; `ItemKind::RunningContainer` maps to `Group::Docker`; running lines come first under the cap |
| `window/cleanup_drawer/tests/running_ticks.rs` (PD.T3) | an orphan is ticked, but not with a pane open; other `Why`s start unticked; the group checkbox never ticks one; `is_safe_auto` and `from_phone` are false; a phone request naming a running unit is refused with `ComputerOnly`; a phone request naming only other ids, while an orphan is ticked in the drawer, picks no running unit; the confirm note shows only when one is ticked |
| `config/tests/cleanup.rs` (PD.T3) | the defaults; a 0 and a bad keep name refuse the file |
| `control/client/cleanup/tests/running.rs` (PD.T3) | the text of a running line and of `running container` |
| `cleanup/tests/remove.rs` (PD.T3, existing, one arm) | the only option of `ContainerStop` is `--host` |
| `cleanup/tests/scan.rs` (PD.T3, existing callers) | the 3 callers pass temp paths; `classify` runs and the sample file is written only when not cancelled; a failed save leaves the report intact |
| `cleanup/remove/stop/tests.rs` (PD.T4) | with a fake `docker` script that logs its arguments: each refusal (endpoint, no longer running, a member paused or restarting still counts as present, new `StartedAt`, new project member, keep label added, folder back, task active again, counters moved, less than 60 s since the sample, restart policy or `OpenStdin` changed for `Idle`/`LongRunning`, an inspect failing with anything but `No such container`); every `Why` must still hold; stops by id newest first, with no `-t`; a cancel between containers stops the rest; a failure on the second of three containers leaves the third and gives `Partial { stopped: 1, total: 3 }`; nothing but `container ls`, `container inspect` and `container stop` runs; `freed` is unknown and worded "Stopped" |

(b) is proven by unit tests only. The smoke cannot wait hours.

**Smoke additions** (run once in P6.T1, with the other smoke steps, on a Linux desktop with Docker):

9. Make `~/ofa-smoke/stack` with a compose file of two `alpine` services running `sleep infinity`, one of them with
   `restart: unless-stopped`. Run `docker compose up -d` there, then `rm -rf ~/ofa-smoke/stack`.
10. Run `docker run -d --name ofa-smoke-keep --label ofa.keep=true alpine sleep infinity` and
    `docker run -d --rm --name ofa-smoke-rm alpine sleep infinity`.
11. Rescan. Expect:
    - one row for the `stack` project, "(2 containers)", ticked, with "Its project folder is gone" (`~/ofa-smoke`
      is not a Git work tree);
    - no row for `ofa-smoke-keep` or `ofa-smoke-rm`;
    - on a paired phone, the `stack` row is visible and cannot be ticked.
12. Note `docker volume ls`, then confirm. Both `stack` containers show `Exited` in `docker ps -a`, and
    `docker volume ls` is unchanged. The next scan lists them as stopped containers, unticked.
    `ofa cleanup --wait 300 --json | jq '.state'` showed the `running` line before the stop.
13. Clean up by hand: `docker rm -f ofa-smoke-keep ofa-smoke-rm`, and remove the two stopped `stack` containers.


## Risks and mitigations

- **Deleting user data.**
  - `.venv` can hold packages installed by hand. It starts unticked, is never sent to the phone and never AI-picked,
    and its description says why.
  - `dist` can be a release someone keeps. It is offered only where a repository ignores it, and starts unticked.
  - `coverage` is a common name, so it needs specific report files inside.
  - Snap old revision data is never ticked and stays at the computer. It is offered only when snapd no longer mounts
    that revision.
  - `~/.android` and poetry `virtualenvs` are excluded.
- **Git in repositories the user never opened.** The walk now runs `git check-ignore` and `git ls-files` in any
  repository under `$HOME`, unpacked archives included. The existing `git_args` (`cleanup.rs`) already passes
  `-c core.fsmonitor=false --no-optional-locks` and `GIT_OPTIONAL_LOCKS=0`, so a hostile repository's fsmonitor hook
  never runs and nothing is written. The walk reuses `git_allows` unchanged and keeps those settings.
- **Unsafe intermediate state.** The tick, AI and phone rules change in P1.T2, before P2.T1 can offer any new kind.
- **Merged worktree removal widening.** `REBUILDABLE` stays fixed, and a test pins it.
- **Scanning `$HOME`.** The walk has a hard directory cap, a depth cap, a found cap and one deadline. It skips hidden
  directories, virtualenvs and tool homes, never enters a candidate or `node_modules`, and skips network homes.
  Mounts under `$HOME` are other devices and are never entered. Its progress shows all along.
- **pnpm and hard links.** A pnpm-installed `node_modules` shares inodes with the store. The 2026-11-28 plan left the
  store out for that reason. What changed: home entries now show `up to` for an exact size (`size_bound`), so the
  store row is honest. It starts unticked.
- **Root.**
  - The flags take no arguments, and the paths are fixed.
  - The helper checks each directory is a real root-owned directory.
  - `find` never follows links and never crosses a device.
  - The journal is excluded without `-prune`.
  - The new flags are never in the remembered rule.
  - V4 reinstalls over V3.
  - Rotated logs changed in the last 60 minutes are left alone, so logrotate can finish.
  - A sweep never runs outside the helper.
- **Permissions.** Unreadable directories give `AtLeast` sizes, never a made-up zero.
- **Scan time.** The walk can add up to 120 s, and the home groups up to 30 s more. The drawer shows steps all along.
- **File-size limit.**
  - `cleanup/remove/system.rs` (985 lines) is split first (P1.T1).
  - Watch these files:
    - `window/cleanup_drawer.rs` (943): not edited, except one line in PD.T3.
    - `cleanup/tests/remove.rs` (814), `cleanup/tests/home.rs` (762) and `cleanup/tests/root_flow.rs` (737): not
      edited, except one match arm in `cleanup/tests/remove.rs` in PD.T3.
    - `cleanup/system.rs` (728): it gets only a `mod` line and a dispatch.
    - `window/cleanup_drawer/removal.rs` (717): not edited.
    - `cleanup/remove/home.rs` (700): one call, plus the moved `read_mountinfo`, which shrinks it.
  - New code and tests go in new files.

## Merge hotspots with the dispatch-hub work

- `control/protocol.rs` `PROTOCOL_VERSION` and its doc lines. Each bump takes the current value + 1 at landing time
  and adds its own doc line; no one edits an older line. P1.T2 took 8 and the hub's P3.T1 took 9. Re-read the
  constant on the base just before merging, and bump once more if it moved.
- `docs/cli.md` and `skills/ofa-browser/SKILL.md`. Both features add text, so P5.T1 edits them last, after a rebase.
- `error.rs` at the crate root is **not touched**. New errors hang off `cleanup::Error` (`cleanup.rs`), the module's
  own enum, with `#[error(transparent)] Projects(#[from] projects::Error)` kept sorted.
- `i18n/vi/integrations.tsv` is **not touched**: the rows go in `window.tsv`.
- PD adds more:
  - `config.rs`: the hub added `[tasks]` there (7 lines, uncommitted); PD.T3 adds `[cleanup]` beside it.
  - `crates/ofa/Cargo.toml`: PD.T2 adds rustix's `time` feature on the member's `cfg(unix)` line, not in the root.
  - `control/protocol.rs`: PD.T3 takes the next version, as above.
  - `control/client/cleanup/text.rs`: P5.T1 and PD.T3 both edit it. P5.T1 already ran once; PD.T3 re-reads
    `text.rs` before editing and keeps P5.T1's `outside_repo` text. Any later P5.T1 pass runs after PD.T3.
  - `i18n/vi/window.tsv`: P1.T2, P1.T3 and PD.T3 add rows. Rebase before PD.T3.
  - (d) reads `ledger::{Store, Task, TaskState}` (`ledger.rs:51-55`), which the hub's uncommitted work exports. PD
    must land after it.

## Testing

Tests for **new modules** live in the module's own `tests.rs` (`#[cfg(test)] mod tests;` in the module, per AGENTS.md).
No shared test list is edited, so parallel tasks do not collide. Tests for **changed existing modules** go in new
topic files under `cleanup/tests/` or `window/cleanup_drawer/tests/`. P1.T2 creates those files, holding only a doc
comment, and their `mod` lines.

| Test file | Covers |
|---|---|
| `cleanup/tests/wire_groups.rs` (P1.T2) | no `Group` name equals a `SystemPart` name; a serde round trip of every `Group`, `ItemKind`, `Kind` and `Part`; `!rebuildable(".venv")` and the pinned `REBUILDABLE` list |
| `window/cleanup_drawer/tests/artifact_ticks.rs` (P1.T2) | `ticked_by_default`, `from_phone` and `is_safe_auto` for `Venv`, `Dist`, `Cargo`, outside-repo, walked, busy, `SnapUserData` and `Entry::Sweep`; an old-kind Herdr cache keeps `phone_ok` true |
| `cleanup/tests/caps.rs` (P1.T4) | the size sort before capping; Logs is not hidden by 30 larger app-cache rows; one-entry system parts come first |
| `cleanup/tests/artifacts.rs` (P2.T1) | `kind_of` for each new kind with and without its marker; `pycache_only_pyc`; `Kind::ticked` and `Kind::outside_repo` |
| `cleanup/projects/tests.rs` (P2.T2) | hidden directories not entered, but `.venv` found; a directory with `pyvenv.cfg` not entered; a link not followed; `SKIP_TOP` honoured; nested repository tops; the depth, directory and found caps set `incomplete`; cancel returns `Error::Cancelled`; a Herdr root is skipped; outside-repo `dist` is refused; a busy project; an in-repo candidate that Git tracks a file in is refused; a `$HOME/.git` ignoring `*` does not make artifacts in-repo |
| `cleanup/tests/remove_artifacts.rs` (P2.T3) | an outside-repo cache that now sits in a new repository gives `GitKeeps`; a removed marker gives `MarkerGone`; a link swap gives `Link`; `__pycache__` with a `.py` inside gives `MarkerGone`; a `$HOME/.git` that ignores `*` is not taken as the repository |
| `cleanup/tests/home_rows.rs` (P3.T1) | each new row found or not; ticked only with its marker; poetry `virtualenvs` never offered; the new `Dirs` fields from the environment |
| `cleanup/home/rustup/tests.rs`, `cleanup/home/snaps/tests.rs`, `cleanup/home/mounts/tests.rs`, `cleanup/remove/home/precheck/tests.rs` (P3.T2) | default and override toolchains not offered; a bad `settings.toml` offers none; a snap revision offered only when unmounted, never `current` or `common`, and invalid names refused; the mountinfo parser on fixtures with `\040`; network types and the home mount skipped; precheck gives `SnapActive` and `InUse` |
| `cleanup/system/sweep/tests.rs` (P4.T1) | the `rotated_name` table (`syslog.1`, `dpkg.log.2.gz` and `x.old` match; `mysql-bin.000123`, `syslog` and `a.1234` do not); previews on a fixture made `0555` after setup are read-only (result and every mtime unchanged); a link or wrong owner gives no entry |
| `cleanup/remove/system/sweep/tests.rs` (P4.T2) | **`find` behaviour**: run `/usr/bin/find` with `sweep_find_args(part, <tmpdir>)`, `-delete` included, on a fixture with `journal/system@x.journal`, `journal/x.1`, `syslog`, `syslog.1`, `dpkg.log.2.gz`, `mysql/mysql-bin.000123`, a link `evil.1 -> /etc/hostname-copy` and a back-dated mtime; afterwards exactly the expected files are gone, `journal/` is intact and the link's target is intact; the set `rotated_logs(tempdir)` offered before equals the set deleted |
| `cleanup/tests/polkit_v4.rs` (P4.T2) | `HELPER_VERSION` is V4; the script holds each generated line verbatim; `batch_args(&Ops{..})` with sweeps; remembered lines exclude sweep flags; `sh -n` passes on the script; an unknown flag and an argument after a sweep flag exit 2 (`/bin/sh -c inline_batch_script()`, as at `tests/polkit.rs:194`); a sweep-only batch gives no `single_program_args` |
| `control/client/cleanup/tests/kinds.rs` (P5.T1, existing file, 246 lines) | the text of each new kind, and `outside_repo` |

The helper's fixed-path ops cannot run in tests: they need root and real `/var` paths. The `find` expression is
proven on a tempdir through `sweep_find_args`. The script is proven to contain exactly those lines. The directory
checks run in the smoke test.

Gates: `just format`, `just ci`, `just lint-linux`, and `just lint-windows` (the new code is behind
`cfg(target_os = "linux")`).

**Smoke** (manual, once at the end, P6.T1), on a Linux desktop:

1. Make `~/ofa-smoke/repo` and `~/ofa-smoke/plain`.
   - `repo`: run `git init`, and set `.gitignore` to `node_modules`, `.venv`, `dist` and `.pytest_cache`, one per
     line. Add `package.json`, `node_modules/x` and `dist/a.js`, run `python3 -m venv .venv`, and create
     `.pytest_cache/CACHEDIR.TAG`.
   - `plain`: `package.json` and `node_modules/x`, with no git.
2. Open Clean up without a Herdr workspace on `~/ofa-smoke`. Expect:
   - every `ofa-smoke` item unticked;
   - `repo/node_modules` and `.pytest_cache` with "Not in a Herdr workspace";
   - `.venv` with its Python environment warning;
   - `plain/node_modules` with "Not in a Git repository".
3. Run `cd ~/ofa-smoke/repo` in a terminal outside Herdr and rescan. The `repo` items now say "A program is working
   in this project". Close that terminal.
4. Tick everything under `ofa-smoke`. Before confirming, run `git add -f dist/a.js && git commit -m x`. Then confirm.
   `dist` is skipped because Git keeps it. The rest is removed.
5. **This step deletes every rotated log on the test machine, not only the smoke file.** Run it only where that is
   acceptable. Run `sudo touch -d '2 hours ago' /var/log/ofa-smoke.log.1`, tick "Rotated system logs" only, and
   clean. Expect:
   - exactly one password prompt;
   - `/var/log/ofa-smoke.log.1` is gone;
   - `/var/log/syslog` and every file under `/var/log/journal` are untouched (compare `ls -l` before and after).
6. Run `ofa cleanup --wait 300 --json | jq '.state'`. It lists the new parts and kinds, and the text output prints
   them.
7. On a paired phone with `confirm_on_phone`: `.venv`, `plain/node_modules` and the system parts cannot be ticked.
   `repo/node_modules` (recreate it) can be ticked on the phone, and it cleans after the 10 s countdown.
8. Run `head -2 /usr/local/libexec/ofa-cleanup-helper`. It shows `V4`.

## Open questions (the defaults apply unless the user changes them)

1. Flatpak unused runtimes: **deferred**. There is no provably read-only preview.
2. Root-owned `/var/tmp` entries: **not planned**. `systemd-tmpfiles-clean.timer` covers them.
3. The Android SDK, AVDs and `~/.android`: **not planned**, because of the signing keys.
4. Hide toolchains that a `rust-toolchain.toml` found by the walk pins: **no**. Toolchain rows are always unticked,
   and their description warns.
5. Projects inside hidden folders (for example `~/.config/foo/node_modules`): **not scanned**.
6. Retitle the "Build caches" group: **no**.
7. Artifacts outside a Git repository: **unticked**, every kind.
8. Snap download cache size: **unknown**.
9. Rotated log age guard: **60 minutes**.
10. Home-group `DEADLINE`: **90 s** (from 60 s).
11. Artifacts the `$HOME` walk finds in a repository (not in a Herdr checkout): **unticked**. Only Herdr checkouts'
    caches start ticked, as today.
12. Containers started with `--rm` (`AutoRemove`): **never offered**. A stop would delete them and their anonymous
    volumes.
13. testcontainers (`org.testcontainers=true`): **never offered**.
14. Containers with stdin open: **excluded from (b) and (c)**. (a) and (d) still apply.
15. Restart policies `always` and `unless-stopped`: **excluded from (b) and (c)**. (a) and (d) still apply.
16. A task label (for example `ofa.task=<id>`) so (d) can match a plain `docker run` container: **not now**. (d)
    matches only a compose `working_dir` inside a task worktree. A label would need OFA to give each agent its task
    id, and the managed skill to tell agents to add it.
17. Compose grouping: **one row per project**, not per container. Stopping half a stack is the worse failure.
18. Thresholds: **24 hours** idle and **14 days** uptime, set in `[cleanup]`. The idle rates are fixed constants:
    **0.5 % of one core** and **64 KiB per hour** of network traffic.
19. Stop timeout: **the daemon's default** (the container's `StopTimeout`, else 10 s), then Docker kills the
    container. OFA passes no `-t`.
20. A setting to turn off (b), (c) or (d): **not now**. All three start unticked.
21. VS Code devcontainers (the `devcontainer.local_folder` label) treated like a compose `working_dir` for (a):
    **no**.
22. The keep label's name: **`ofa.keep=true`**, the user's wording, not a reverse-DNS key.
23. (a) by a missing folder outside `$HOME`: **not orphaned**. Only `ENOENT` under `$HOME`, reached without a link,
    on `$HOME`'s device, counts.
24. A project folder that was renamed or moved (the stack still runs, its files live elsewhere): **counted as
    orphaned**, as compose itself cannot find it either. The row starts ticked only outside a Git work tree, and the
    stop keeps the data. Matching a moved folder (by compose file hash or volume names) is not planned.

P0.T1 result (2026-12-21): no drift except `window/cleanup_drawer/rows.rs` `struct Group` now at line 157. Machine fact for the rustup finder: rustup here is the snap (`/snap/bin/rustup`, a link to `/usr/bin/snap`; no `/usr/bin/rustup`); `~/.rustup/settings.toml` exists. The finder must read `settings.toml` and `~/.rustup/toolchains` directly rather than rely on a `rustup` binary on PATH.

## Phases

Each phase builds, passes `just ci`, and can merge on its own. Severity follows feature-workflow: critical means it
touches deletion of user data, root, IPC/wire, or shared callers.

| Kind of task | Worker | Reviewer |
|---|---|---|
| lookup | haiku low | none |
| pattern code, tests, docs | sonnet medium | opus medium |
| new logic | opus medium | opus high |
| critical | opus high | opus high + advisor |

Base: a `git stash create` snapshot of the working tree, as in the dispatch-hub plan. A task's diff is
`git diff <base> -- <its files>`.

### P0: re-check

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P0.T1 (Base: 32bff1a27266; done) | none (read only) | Grep every symbol cited in "Current code" and compare line numbers with the base. Check that `android/app/build.gradle.kts` has the `testDebugUnitTest` task. | A drift list, or "no drift" | lookup | low | haiku low | none |

### P1: groundwork (sequential: T1, T2, T3, T4)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P1.T1 (Base: 12fadf9180b9; done, move verified by token diff) | `cleanup/remove/system.rs`, new `cleanup/remove/system/batch.rs` | Move `prepare_packages`, `prepare_snaps`, `batch_flags`, `single_program_args`, `inline_batch_args`, `run_batch`, `finish_batch` and `record_verdict` into `batch.rs`. No behaviour change. | `cargo test -p ofa cleanup::` green; both files ≤ 700 lines; the diff is moves only | pattern | critical (root path) | opus high | opus high + advisor |
| P1.T2 (Base: b468332cc15d; reviewed 2026-12-22, no blockers; group tick uses safe()) | `cleanup.rs` (`Kind`, `ARTIFACTS`, `REBUILDABLE` names-only, `mod projects`, `Error::Projects`); `cleanup/caches.rs` (`Cache` fields and `Cache::safe`; new `kind_of` arms return false); new `cleanup/projects.rs` and `cleanup/projects/walk.rs` (stubs); `cleanup/home.rs` (`Scope::{OldRevision,Toolchain}`, `mod rustup; mod snaps; mod mounts;`, `procs` visibility); new `cleanup/home/{rustup,snaps,mounts}.rs` (empty); `cleanup/home/table.rs` and `cleanup/home/find.rs` (new `Find` variants with empty arms); `cleanup/remove.rs` (`Changed::InUse`); `cleanup/remove/home.rs` (`mod precheck;` and a no-op `precheck::check`); new `cleanup/remove/home/precheck.rs`; `cleanup/system.rs` (`Part` ×4, `Entry::Sweep`, `FIND`, `mod sweep;`; no entry yet); new `cleanup/system/sweep.rs` (empty); `cleanup/remove/system.rs` (`mod sweep;`); new `cleanup/remove/system/sweep.rs` (empty); `cleanup/overview.rs` (`ItemKind` ×6, `size_bound`, `CacheLine.outside_repo`); `cleanup/report.rs` (`Logs`, `From<ItemKind>`); `cleanup/ai_pick.rs`; `control/protocol.rs` (8); `control/client/cleanup/text.rs` (arms with final text); `window/cleanup_drawer/{rows,palette,pick,home_rows}.rs` (exhaustive arms, ticks); `window/cleanup_drawer/phone/lines.rs` (`from_phone`); `window/cleanup_drawer/reasons.rs` (`Changed::InUse` text); `cleanup/remove/home.rs` scope match (`:282-314`, new scopes act like `Whole`); `window/cleanup_drawer/home_rows.rs` scope notes (`:23-26`); `cleanup/home/find.rs` `size` match (`:298`); `i18n/vi/window.tsv` (rows for the strings this task adds); `cleanup/tests.rs` and `window/cleanup_drawer/tests.rs` (`mod` lines for every new topic file); new topic files `cleanup/tests/{wire_groups,caps,artifacts,remove_artifacts,home_rows,polkit_v4}.rs` and `window/cleanup_drawer/tests/artifact_ticks.rs` (doc comment only, except the two this task fills); `cleanup/tests.rs:141-155` | Every new variant and `mod` line, the shared struct fields, the `REBUILDABLE`/`ARTIFACTS` split, `PROTOCOL_VERSION` 8, and the tick, AI and phone rules. Nothing new is offered yet. Items nothing builds yet carry `#[expect(dead_code, reason = "...")]`, each removed by the task that first uses it: `Kind::outside_repo` (P2.T2), the three new `Find` variants and `SnapFind` (P3.T2), `Scope::{OldRevision,Toolchain}` (P3.T2), `Changed::InUse` (P3.T2), `Entry::Sweep` (P4.T1). | `just ci` green; `wire_groups` and `artifact_ticks` green | new logic, many callers | critical (wire, AI and phone rules) | opus high | opus high + advisor |
| P1.T3 | `window/cleanup_drawer/home_rows.rs` (descriptions), `window/cleanup_drawer/rows.rs` (the Logs title), `i18n/vi/window.tsv` | Every remaining new `tr()` string (those P1.T2 did not add) and its vi row | `just check-i18n` green; `cargo test -p ofa cleanup_drawer::` green | pattern | normal | sonnet medium | opus medium |
| P1.T4 | `cleanup/overview.rs` (`caches`, `home`, `system` sort), `window/cleanup_drawer/phone/lines.rs` (cap per `FreedGroup` after the sort), `cleanup/tests/caps.rs` | Line caps, as in "Line caps" | `cargo test -p ofa cleanup::tests::caps`, `cleanup::tests::overview`, `cleanup_drawer::tests::phone_lines` and `control::client::cleanup` green | logic | normal | opus medium | opus high |

### PD: stop running Docker containers no longer in use

The design is under "Stop running Docker containers no longer in use (PD)".

Order: P1, then PD.T1 and PD.T2 alongside P2-P4. PD.T3 and PD.T4 start after P2.T3 and P3.T2 land. PD.T5 runs in P5,
after P5.T1 and P5.T2. P6 runs last.

- **PD.T1 and PD.T2 can run in parallel with P2, P3 and P4.** They edit only `cleanup/docker.rs`, new files under
  `cleanup/docker/`, `cleanup/tests/docker.rs`, `cleanup/tests/docker_df.rs` and `crates/ofa/Cargo.toml`. None of
  those is in a P2-P4 write-set. Add their file lists to the `comm -12` check after the P4 table. They add no file
  under `cleanup/tests/` (that needs a `mod` line in `cleanup/tests.rs`, which P1 holds); new tests go under
  `cleanup/docker/running/tests/` and `cleanup/docker/activity/`.
- **PD.T3 and PD.T4 cannot.** They need `cleanup/remove.rs` (P3 owns it), and `cleanup/remove/local.rs`,
  `cleanup/scan.rs` and `cleanup.rs` (P2 owns them). They also need the P1 shared files (`overview.rs`, `report.rs`,
  `ai_pick.rs`, the drawer and `window.tsv`), which no P2-P4 task edits.
- PD.T5 edits P5's files, so it runs after them.
- Hotspots with the dispatch hub and P5: `config.rs`, `control/protocol.rs`, `control/client/cleanup/text.rs` and
  `i18n/vi/window.tsv` (PD.T3), and `crates/ofa/Cargo.toml` (PD.T2). Rebase before each.

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| PD.T1 | `cleanup/docker.rs` (`mod running; mod activity;`, a `running` field in `DockerItems`, the running listing step in `scan_with`); new `cleanup/docker/running.rs`, `running/tests.rs` and `running/tests/*.rs`; new `cleanup/docker/activity.rs` (empty, for PD.T2); `cleanup/tests/docker.rs` and `cleanup/tests/docker_df.rs` (their fake `docker` scripts answer the new listing) | `running_args`, `inspect_args`, `recheck_args`, strict parsing, complete units, exclusions, and the pure checks for (a) (the component walk and the work-tree flag), (c) and (d), including the read-only ledger lookup. Items nothing calls yet carry `#[expect(dead_code, reason = "...")]`, which PD.T3 removes. | `cargo test -p ofa cleanup::docker`, `cleanup::tests::docker` and `cleanup::tests::docker_df` green; the read-only args test green; `just lint-linux` and `just lint-windows` clean | new logic | critical (decides what is offered and ticked to stop) | opus high | opus high + advisor |
| PD.T2 | `cleanup/docker/activity.rs` and `activity/tests.rs`; `crates/ofa/Cargo.toml` (rustix `time` feature only) | Counter reads behind the cgroup-id guard (read before and after the counters), samples keyed by id and `StartedAt`, monotonic awake time (going backwards resets), the `quiet_since` rule, and the bounded state file at a path the caller gives; a failed save is an error the caller ignores. Its items carry `#[expect(dead_code, reason = "...")]` until PD.T3 calls them. | `cargo test -p ofa cleanup::docker::activity` green; `cargo metadata --locked` shows no lockfile change | new logic | critical (decides idle; the scan's only write) | opus high | opus high + advisor |
| PD.T3 | `cleanup.rs` (re-exports; the `:1-7` doc comment on the scan's one write); `cleanup/remove.rs` (`Target::Running`, `Changed::{NoLongerRunning, NoLongerUnused}`, minting in `Report::items`); `cleanup/remove/local.rs` (the `ContainerStop` line, the `freed` arm, and a `Remover` arm that returns `Reason::Unsupported` until PD.T4); `cleanup/scan.rs` (`Input.running`, `classify` and the sample save in `scan_with`, its paths parameter, the `scan()` doc comment); `cleanup/tests/scan.rs` (its 3 callers pass temp paths); `cleanup/docker/running.rs` (`classify`; drop the `expect`s here and in `activity.rs`); `cleanup/docker/activity.rs` (the `expect`s only); `cleanup/overview.rs` (`ItemKind::RunningContainer`, `DockerLine::Running`, `RunningWhy`, line order, `ItemRef`, `size_bound`); `cleanup/report.rs`; `cleanup/ai_pick.rs`; `control/protocol.rs` (current `PROTOCOL_VERSION` + 1 at landing, likely 10, with its own doc line; never edit an older line); `control/client/cleanup/text.rs` (re-read first: P5.T1 already edited it), `control/client/cleanup/tests.rs` (`mod running;`) and new `tests/running.rs`; `window/cleanup_drawer/{pick,rows,reasons,view,report}.rs` (`report.rs`: "Stopped {} containers"); `window/cleanup_drawer/phone/lines.rs`; `window/cleanup_drawer.rs` (one line after `Input::new`); `config.rs` and new `config/cleanup.rs`; `config/tests.rs` (`mod cleanup;`) and new `config/tests/cleanup.rs`; `i18n/vi/window.tsv`; `cleanup/tests.rs` and `window/cleanup_drawer/tests.rs` (`mod` lines); new `cleanup/tests/running_wire.rs` and `window/cleanup_drawer/tests/running_ticks.rs`; `cleanup/tests/remove.rs` (the `ContainerStop` arm); `remove.rs` `Error::Stop` for the typed partial failure | Every new variant and arm, the wire, the tick, AI and phone rules, the confirm note, the config, the CLI text and the vi rows. `Report::items` mints `Target::Running`, so the tick, phone and confirm tests have real items. The `Remover` arm still returns `Reason::Unsupported`, so a confirmed stop is skipped, never run, until PD.T4. | `just ci` green; the new topic tests green; `just lint-linux` and `just lint-windows` clean | new logic, many callers | critical (wire, ticks, phone rule) | opus high | opus high + advisor |
| PD.T4 | new `cleanup/remove/stop.rs` and `remove/stop/tests.rs`; `cleanup/remove.rs` (`mod stop;`); `cleanup/remove/local.rs` (the `Remover` arm calls `stop`; one running listing kept per `RELIST`) | The re-check before the stop (endpoint, `recheck_args` set equality, same `StartedAt`, exclusions, restart policy and `OpenStdin` for `Idle`/`LongRunning`, every `Why`, the 60 s idle minimum), the stop by id newest first with a cancel check between containers, and `stop::Error::Partial` | `just ci` green; `cargo test -p ofa cleanup::remove::stop`, `cleanup::tests::remove` and `cleanup_drawer::` green; `just lint-linux` and `just lint-windows` clean | new logic | critical (stops containers) | opus high | opus high + advisor |
| PD.T5 (in P5, after P5.T1 and P5.T2) | `docs/cli.md` (`running_container`, the `running` Docker line, the protocol note); `docs/user-guide.md` §6.7; `skills/ofa-browser/SKILL.md` (in the description and table row, "Docker" becomes "Docker, including stopping containers no longer in use"; keep the `name`); `crates/ofa/config-gpui.example.toml` (a commented `[cleanup]`); Android `CleanupVisuals.kt` and both `strings.xml` (a label for `running_container`) | Docs, skill, config example and the phone label; no logic change | `git diff --check` clean; paths and links checked by hand; `cd android && ./gradlew :app:testDebugUnitTest` green | pattern, docs | normal | sonnet medium | opus medium |

### P2, P3 and P4 run in parallel (disjoint write-sets)

**P2: project artifacts in `$HOME`**

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P2.T1 | `cleanup/caches.rs` (`kind_of` arms, `pycache_only_pyc`), `cleanup/tests/artifacts.rs` | The marker for every new kind | `cargo test -p ofa cleanup::tests::artifacts` green | new logic | critical (decides deletion) | opus high | opus high + advisor |
| P2.T2 | `cleanup/projects.rs`, `cleanup/projects/walk.rs`, new `cleanup/projects/tests.rs`, `cleanup/scan.rs` (call after the Herdr roots; `busy` for Herdr roots), `cleanup.rs` (drop the `expect` on `Kind::outside_repo`) | The bounded walk, repository grouping, git batches, sizing under `HOME_DEADLINE`, busy projects, the network-home skip and progress | `cargo test -p ofa cleanup::projects` and `cleanup::tests::scan` green | new logic | critical | opus high | opus high + advisor |
| P2.T3 | `cleanup/remove/local.rs` (`remove_cache`), `cleanup/tests/remove_artifacts.rs` | The outside-repo re-check path | `cargo test -p ofa cleanup::tests::remove_artifacts` and `cleanup::tests::remove` green | logic | critical (deletion) | opus high | opus high + advisor |

P2 runs in order: T1, then T2, then T3. T2 removes the `expect(dead_code)` on `Kind::outside_repo`, which T3 also
uses, so T3 must start after T2 lands.

**P3: home rows** (sequential: T1, then T2; both edit `table.rs`)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P3.T1 | `cleanup/home/table.rs`, `cleanup/home/dirs.rs`, `cleanup/home.rs` (`DEADLINE` 90 s), `cleanup/tests/home_rows.rs` | The new `Base`s, `Dirs` fields and `protected()`; the `Logs` group; rows for pnpm, uv, poetry, composer, ccache, sccache, Playwright, Cypress, flatpak app caches, `/var/tmp`, `.xsession-errors.old` and state logs | `cargo test -p ofa cleanup::tests::home_rows` and `cleanup::tests::home` green | pattern + small logic | critical (deletion) | opus high | opus high + advisor |
| P3.T2 | `cleanup/home/{rustup,snaps,mounts}.rs` and their `tests.rs`, `cleanup/home/find.rs` (arms), `cleanup/home/table.rs` (their rows; drop the `expect`s), `cleanup/home.rs` and `cleanup/remove.rs` (drop the `expect`s), `cleanup/remove/home.rs` (import the moved `read_mountinfo`), `cleanup/remove/home/precheck.rs` and its `tests.rs` | Toolchains, snap caches and old revision data, Trash on other mounts, and the prechecks | the new tests green; `cleanup::tests::home_remove` and `cleanup::tests::home_race` green | new logic | critical (deletion) | opus high | opus high + advisor |

**P4: root parts** (sequential: T1, then T2)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P4.T1 | `cleanup/system/sweep.rs` and its `tests.rs`, `cleanup/system.rs` (preview dispatch for the 4 parts; drop the `expect` on `Entry::Sweep`) | Read-only previews, `rotated_name`, `sweep_find_args`, and the owner and link checks | `cargo test -p ofa cleanup::system` green, the read-only test included | new logic | critical (root) | opus high | opus high + advisor |
| P4.T2 | `cleanup/polkit.rs`, `cleanup/remove/system.rs`, `cleanup/remove/system/batch.rs`, `cleanup/remove/system/sweep.rs` and its `tests.rs`, `cleanup/tests/polkit_v4.rs`, `cleanup/tests/polkit.rs` (the `batch_args` call shape only) | Helper V4 built from `sweep_find_args`, the `Ops` struct, no single-program path for sweeps, and the measure after the run (also after a batch error; see the design) | `cargo test -p ofa cleanup::` green, the `find` behaviour and `sh -n` tests included; `grep -c 'OFA-CLEANUP-HELPER-V4' crates/ofa/src/cleanup/polkit.rs` = 1 | new logic | critical (root) | opus high | opus high + advisor |

Before dispatching P2, P3 and P4, write each task's file list to a file and run `comm -12` on each sorted pair. It
must print nothing. By construction P2 owns `cleanup.rs`, `caches.rs`, `projects/**`, `scan.rs` and
`remove/local.rs`. P3 owns `home/**`, `home.rs`, `remove.rs` and `remove/home*`. P4 owns `system*`, `polkit.rs` and
`remove/system*`. P1 holds every other shared file.

### P5: command line, docs, skill, Android (after P2-P4; rebase on the dispatch hub first)

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P5.T1 | `control/client/cleanup/text.rs` (the `outside_repo` text), `control/client/cleanup/tests/kinds.rs`, `docs/cli.md`, `skills/ofa-browser/SKILL.md` | As in "Command line, docs and skill" | `cargo test -p ofa control::client::cleanup` green; `git diff --check` clean; paths and links checked by hand | pattern, docs | normal | sonnet medium | opus medium |
| P5.T2 | `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/CleanupVisuals.kt`, `android/app/src/main/res/values/strings.xml`, `android/app/src/main/res/values-vi/strings.xml` | A label and colour for `logs`, and labels for the new kinds; no logic change | `cd android && ./gradlew :app:testDebugUnitTest` green (task name checked in P0.T1) | pattern | normal | sonnet medium | opus medium |

P5.T1 and P5.T2 can run in parallel.

### P6: smoke and final gates

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P6.T1 | none | `just format`, `just ci`, `just lint-linux` and `just lint-windows`; then the 8 smoke steps under "Testing" and steps 9-13 under PD's "Tests" on a Linux desktop, with results recorded in the PR QA checklist | All gates green, and each smoke step's result written down, failures stated plainly | lookup + manual | critical (runs root deletion) | the main session, with the user present (step 5 needs the password) | advisor |
