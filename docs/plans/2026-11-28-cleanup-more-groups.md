# Clean up: more junk groups, root groups, and a livelier drawer

Status: plan reviewed 2026-11-28 (advisor 3 rounds; round-3 blocker fixed as advised, accepted by user)
Path: full (deletes user data, runs privileged commands, changes the control protocol)

## Goal and scope

Extend the desktop Clean up drawer (`crates/ofa/src/cleanup/`, `window/cleanup_drawer/`) beyond merged
worktrees, in-checkout build caches and Docker. The user picked every group below on 2026-11-28, and asked for
a livelier drawer: colours, charts, animations, a before/after report, and a live line naming what runs.

The user installs OFA as an AppImage. The updater's root helper needs `/usr/bin/ofa` from a native package, so it is
not reused. On 2026-11-28 the user chose to have pkexec run fixed system programs directly.

### User groups (no root, Linux)

Display order is fixed and shown to users, so it lives in one ordered table (`HOME_GROUPS`), not under keep-sorted.

| Group | Entries | Ticked by default |
|---|---|---|
| Dev tool caches | cargo `$CARGO_HOME/registry/{cache,src}` and `git/checkouts`; npm `$npm_config_cache` or `~/.npm/_cacache`; yarn `~/.cache/yarn`; pip `$PIP_CACHE_DIR` or `~/.cache/pip`; gradle `$GRADLE_USER_HOME/caches`; maven `~/.m2/repository`; go `$GOCACHE` or `~/.cache/go-build` | yes, except maven; no for any whose tool is running, matched on comm or cmdline: `cargo`, `rustc`; java with `GradleDaemon`; `npm` or `npm-cli.js` in cmdline (not plain `node`, which Claude Code and VS Code also run as); `yarn`; `pip`; `go` |
| App caches | `$XDG_CACHE_HOME` (default `~/.cache`) children from an allowlist of known-rebuildable caches (thumbnails, fontconfig, mesa_shader_cache, browser cache dirs under `google-chrome/*/Cache`, `mozilla/firefox/*/cache2`, `chromium/*/Cache`) | allowlisted: yes unless the owning app runs; other children: listed, never ticked |
| Trash and old temp files | Trash as one item (`files/` first, then `info/`, then `expunged/`); `/tmp` top-level entries owned by the user, max(mtime, ctime) of the whole tree older than 7 days | no |
| IDE and agent caches | VS Code `~/.config/Code/{Cache,CachedData,CachedExtensionVSIXs,logs}`; JetBrains `~/.cache/JetBrains/*/caches` and `log`; Claude Code `~/.claude/shell-snapshots/*` and `~/.claude/debug/*`, files older than 7 days only | yes, except VS Code while `code` runs and JetBrains while any JetBrains IDE runs (cmdline contains `com.intellij`) |

pnpm is left out: its store is hard-linked into `node_modules`, so its size does not show what a removal frees.
Herdr logs are left out: their layout belongs to Herdr. Nothing touches settings, history, credentials,
`~/.claude/projects`, models (`~/.cache/huggingface`), Playwright browsers, bazel or pre-commit, which are not on
the allowlist.

### Root groups (Linux with the tool present, through pkexec)

| Group | Preview (unprivileged, read-only) | Action |
|---|---|---|
| apt cache | size of `/var/cache/apt/archives/*.deb` | `pkexec /usr/bin/apt-get clean` |
| Unused packages and old kernels | `apt-get -s autoremove` "Remv" lines, kernels marked, the running kernel's packages (`uname -r`) never offered | `pkexec /usr/bin/dpkg --remove -- <names>` |
| Old snap revisions | `snap list --all`, rows marked `disabled` | `pkexec /usr/bin/snap remove --revision=<rev> -- <name>` per pair |
| System journal | `journalctl --disk-usage`, shown as "at least" when the user cannot read every journal | `pkexec /usr/bin/journalctl --vacuum-size=200M` |

`dpkg --remove` removes only the named packages, never their dependents: it refuses a package something still
depends on, so a package installed between preview and run cannot be removed as a cascade. It removes, it never
purges, so `/etc` configuration stays. Each group is available only when its program exists at that absolute path;
on rpm or Arch machines the apt rows show Unavailable.

Out of scope: macOS and Windows (new groups report Unavailable there); System improve and the update "Run in
background" button (own plans); any control command that removes.

## Expected behaviour

- Open Clean up: the scan adds the user groups and the root groups, with sizes, after Docker. Root groups carry a
  lock badge and the text "Asks for the administrator password, once per command".
- Tick npm and pip and one snap revision, press Clean. The confirmation lists every item and says how many password
  prompts follow. User groups run first, in process. Then each root command runs in turn, each with its own polkit
  prompt.
- Cancel a polkit prompt (pkexec exit 126/127): that command reports "Not authorized", the next one still asks.
- Once a root command starts it cannot be cancelled. The drawer's Cancel disables while it runs and says why:
  dpkg must never be killed mid-transaction.
- An entry that changed since the scan is skipped with a reason, e.g. a symlink swap, a move out of its root, a temp
  tree touched within 7 days or holding a socket, a package that left autoremove or became manual, or a snap revision
  that is now active.
- Live line: the item being removed and, for a program, its exact command line.
- Report: free space before the scan and after the run for `/`, `/var` and the home filesystem, deduplicated by
  mount. `/tmp` on tmpfs is reported as memory. The report also shows bytes freed per group as bars, and the skipped
  items with reasons. A note appears when a Btrfs or ZFS snapshot may keep the space from coming back.

## Design

### Groundwork (P1)

- Split `cleanup/remove.rs` (884 lines) before adding anything: `Selection` and `Outcome` move to
  `cleanup/remove/selection.rs` and `cleanup/remove/outcome.rs`. No behaviour change.
- Wire types stay unit-only, so an old client can decode a new reply where it can. Old `serde_json` decoders still
  fail on unknown variants (`control/socket.rs:409`), so `PROTOCOL_VERSION` goes to 5. A new client facing an old app
  reports the mismatch. An older (v4) CLI facing a new app shows a decode error, and `docs/cli.md` says so.
- P1 also adds the empty hooks both later groups need: `Report` fields, `Overview` groups (`overview.rs:219`), the
  `Report::items` arms (`remove.rs:89`) and the scan phases. P2 and P4 then only fill their own modules. New `ItemKind` variants: `AppCache`, `AptCache`, `AptPackage`, `DevCache`, `IdeCache`,
  `Journal`, `SnapRevision`, `TempEntry`, `Trash`; specifics go in `name`. `Phase` gains `Home` and `System`.
- Live command: the worker sends a progress message `Running { item, command }` to the window, which sets
  `State::Removing { current, command }` (`#[serde(default)]`). Removers never hold `State`.
- Errors: `cleanup::home::Error`, `cleanup::system::Error`, each with `thiserror` and a transparent variant on the
  crate root `Error`, sorted.

### User groups (P2): `cleanup/home.rs`, `cleanup/remove/home.rs`

- `Dirs` is read from the environment once at scan start, kept as `OsString`. A relative or missing `HOME` gives
  Unavailable. Each group root is canonicalized at scan time and becomes that group's allowed root, so a `~/.cache`
  symlinked to another disk still works.
- Scan: `symlink_metadata`. A symlink is never offered. Sizes come from the existing `size()` with its deadline and
  budget, and hard links are counted once by `(dev, ino)`. Freed size is labelled "up to", since another link may
  sit outside the tree.
- Mount points: each group root's `st_dev` is recorded. The walk never descends into a child on another device. An
  entry on another device is never offered. For example, the AppImage's own `/tmp/.mount_OFA*` and an sshfs mount
  under `/tmp` are both skipped. Removal uses a descriptor-based walker of its own instead of `remove_dir_all`:
  - Each directory is opened with `openat(parent_fd, name, O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC)`, through
    `rustix`, following the pattern in `updater/linux/helper/privileged.rs:12-38`.
  - `fstat` on that descriptor checks `st_dev`, and for `/tmp` the owner too.
  - Entries are listed from the descriptor and deleted with `unlinkat` relative to it. No path is resolved again,
    which keeps the symlink-race protection `remove_dir_all` has had since CVE-2022-21658.
  - A test swaps a subdirectory for a symlink partway through and proves nothing outside the tree is removed.
- Running processes: `/proc/*/comm` and `/proc/*/cmdline` are read once on the scan worker, at most 4096 processes.
  Matching uses the fixed tool and app names in `HOME_GROUPS`, not the cache directory names.
- `/tmp`: an entry is offered only when the bounded walk finished, every file in the tree is older than 7 days by
  max(mtime, ctime), its owner is the user, and the tree holds no socket or FIFO. That excludes `tmux-*`, `ssh-*` and
  `herdr-*` directories. A walk that hits its budget counts as "not old".
- Removal recheck, mirroring `remove_cache`: not a symlink; canonical path equals the scanned one; strictly under its
  group's allowed root and not the root itself; `/tmp` entries rechecked for owner, age and sockets; Claude files
  rechecked for age. Dev caches remove the named cache directory, never its parent.

### Report, chart, animation (P3): `window/cleanup_drawer/{report.rs,bars.rs}`

- Disk figures are refreshed on the worker only, since an NFS mount can block. The private `HomeDisk` logic in
  `system_load.rs:142` moves into a shared `disks` helper that returns the mounts for given paths.
- Bars are plain flex divs with widths, not `canvas`, so labels lay out normally. The palette has one hue per group
  (11 groups) from a fixed table checked against both themes, and every row's leading swatch matches its bar.
- Animation, using the existing `with_animation` pattern (`cleanup_drawer.rs:727`, `cleanup_drawer/view.rs:38`):
  - Bars grow in once when the report opens (300 ms ease-out).
  - The progress bar eases from the stored previous value. The element id is keyed on the target value.
  - At most one repeating animation at a time: the running row's pulse.
  - OFA has no reduced-motion setting, so every animation is short and none loops off screen.
- New rendering goes in the new files. `cleanup_drawer.rs` (758 lines) only wires them in.

### Root previews (P4): `cleanup/system.rs`

- Pure argument builders `apt_simulate_args`, `snap_list_args` and `journal_usage_args`, proven read-only like
  `git_args`. Output is bounded by `MAX_OUTPUT` and a timeout, and runs with `LC_ALL=C` and null stdin.
- Pure parsers, tested on fixtures, garbage and oversized input:
  - Package names match `^[a-z0-9][a-z0-9+.-]{0,127}(:[a-z0-9-]{1,32})?$` (multiarch included).
  - Snap names may contain `_` (instance keys). Revisions are digits or `x` plus digits.
- At most 256 packages and 256 snap pairs are offered. The rest are listed as "more not shown".
- Journal reclaimable = max(0, usage − 200 MB).

### Root execution (P5): `cleanup/remove/system.rs`

- The only privileged code. Each command is built by a pure function from validated names, with `--` before the
  names. Programs run by absolute path, with no shell, `env_clear` plus `PATH=/usr/sbin:/usr/bin:/sbin:/bin` and
  `LC_ALL=C`, cwd `/`, and null stdin. stdout and stderr are captured separately and bounded.
- Immediately before `dpkg --remove`, the unprivileged autoremove simulation and `apt-mark showmanual` run again. Only
  names that are still autoremovable and not manual are passed. A held dpkg lock reports "busy" and changes nothing.
- Exit codes: pkexec 126/127 mean not authorized; other nonzero codes are failures, with the bounded stderr tail
  shown. Freed bytes are measured again after each group: apt cache size, journal usage, and each package's
  `dpkg -s` `Status:` line. A line of "deinstall ok config-files" counts as removed; the exit code is not used, since
  it is 0 in that state too.
- The environment is pkexec's own: it keeps `LC_*`, sets its own `PATH` and drops everything else, so
  `DEBIAN_FRONTEND` cannot be passed through. A debconf question in a prerm falls back with null stdin. Native QA
  covers removing an old kernel.
- Root commands run after the user groups, in the order apt cache, packages, snap, journal. The GUI cannot see when
  authorization happens, since pkexec keeps one PID from the prompt through dpkg's exec. Cancel therefore stays
  disabled for the whole pkexec lifetime. On `REMOVE_TIMEOUT` the GUI tries `kill`. Once authorized, the process
  belongs to root, so the kill fails with EPERM and the GUI keeps waiting. That is the safe outcome.

## Files

| Phase | Files |
|---|---|
| P1 | `cleanup/remove.rs` → `remove/{selection,outcome}.rs`, `cleanup/overview.rs`, `cleanup/scan.rs`, `cleanup/state.rs`, `control/protocol.rs`, `control/client/cleanup/text.rs`, `window/cleanup_drawer/{rows.rs,pick.rs,removal.rs}`, `error.rs` |
| P2 | new `cleanup/home.rs`, `cleanup/remove/home.rs`, `window/cleanup_drawer/rows.rs`, `i18n/vi/window.tsv` |
| P3 | new `window/cleanup_drawer/{report.rs,bars.rs}`, new `disks.rs` (from `system_load.rs`), `cleanup_drawer.rs` wiring |
| P4 | new `cleanup/system.rs`, rows and i18n |
| P5 | new `cleanup/remove/system.rs`, `window/cleanup_drawer/removal.rs` (cancel lock, prompt count) |
| Docs | `docs/cli.md` cleanup status output |
| Tests | new files only: `cleanup/tests/{home,tmp_rules,system_parse,system_args}.rs`, `window/cleanup_drawer/tests/{home_groups,report,root_flow}.rs` |

## Risks

- Data loss: Trash and `/tmp` default unticked and are rechecked. Unknown `~/.cache` children are never ticked.
  Claude files are age-gated. The pnpm and Herdr items are dropped.
- Privilege: four fixed programs, validated names only, no shell, `--` before names. dpkg refuses to cascade.
- The residual race between the final simulate and dpkg: a package marked manual in that window could be removed.
  The recheck runs before the polkit prompt, so the window includes however long the user takes at the prompt.
  dpkg still refuses to remove a package something depends on, so the risk stays small. Accepted and documented.
- Native QA for root commands:
  - leave a polkit prompt open past the 600 s timeout
  - quit OFA while dpkg runs; dpkg must finish
  - cancel between two commands
- A Claude shell snapshot older than 7 days can still belong to a session that has been open that long. The risk is
  small, and that sub-item can be unticked.
- `snap` run through pkexec: native QA confirms it prompts and that 126/127 come back on cancel.
- Prompt fatigue: one prompt per root command and per snap revision. The confirmation shows the count.
- Protocol: the version bump may conflict with parallel PRs; rebase resolves it to the next number.
- Platforms: every new group is `cfg(target_os = "linux")`. Run `just lint-linux` and `just lint-windows`.

## Testing

- Pure tests for:
  - path resolution from a fake env and symlinked roots
  - `/tmp` rules: age by ctime, budget, sockets
  - the process match
  - parsers and validators
  - command builders: absolute program, `--`, no user text except validated names
  - every scan argument builder being read-only
- Removal tests in temp dirs for each recheck branch.
- Root execution in tests only through an injected program path pointing at a stub script. A real pkexec never runs
  in tests.
- Headless UI tests: rows, default ticks, the report figures, the cancel lock during a root command.
- Gates: `just format`, `just ci`, `just lint-linux`, `just lint-windows`.
- Native QA on Ubuntu: polkit prompts and cancelling them, every group, light and dark themes, a narrow drawer, and
  the animations.

## Open questions

- None blocking. Maven unticked by default; App cache allowlist starts with the entries listed and grows by table rows.

## Phases

Each phase builds, passes `just ci`, and can merge alone.

| Id | Work | Done when | Critical | Worker | Reviewer |
|---|---|---|---|---|---|
| P1.T1 | Split remove.rs: `Selection`, `Outcome`, and `Remover`/`remove_cache` into `remove/{selection,outcome,local}.rs` (no behaviour change) | `just test` green, remove.rs < 600 lines | no | sonnet medium | opus medium |
| P1.T2 | ItemKind/Phase/State wire additions, protocol 5, text.rs, progress `Running` message, empty Report/Overview/items hooks | control and cleanup tests green | yes (IPC) | opus high | opus high + advisor |
| P2.T1 | home.rs scan, rules, process match + tests | `cargo test -p ofa cleanup::tests::home` green | yes (data) | opus high | opus high + advisor |
| P2.T2 | remove/home.rs rechecks + tests | recheck tests green | yes (deletes) | opus high | opus high + advisor |
| P2.T3 | Drawer rows, ticks, i18n | drawer tests green | no | sonnet medium | opus medium |
| P3.T1 | disks helper on the worker, before/after model | tests green | no | sonnet medium | opus medium |
| P3.T2 | report.rs, bars.rs, palette, animations | headless report tests green, native QA | no | opus medium | opus high |
| P4.T1 | system.rs builders, parsers, validators + tests | parser tests green | yes (system) | opus high | opus high + advisor |
| P5.T1 | remove/system.rs, pkexec flow, cancel lock + stub tests | root_flow tests green, native QA on Ubuntu | yes (root) | opus high | opus high + advisor |

Carried from the P2.T1 review (2026-11-29) into later tasks:
- P2.T2: open the root once and compare `fstat` with the stored `(dev, ino)` of the root and of the entry, then walk
  with `openat(O_NOFOLLOW|O_DIRECTORY|O_CLOEXEC)`. Recheck Temp and OldFiles inside the descriptor walk with
  `fstatat` on the dir fd: owner, age against a cutoff computed at removal time, and no socket, FIFO or device. Refuse
  the entry on the first failure; never reuse the path-based scan checks. Skip children on another device without
  failing the entry. Trash `files/`, `info/` and `expunged/` are opened `O_NOFOLLOW`; a symlink there is nothing to
  remove. When the contents go but the final `rmdir` fails (e.g. `/pip` under a root of `/`), report a partial
  failure, not freed. Tick an `Itself` entry by default only when its owner is the user (`uid == euid`).
- P2.T3: wire the Home rows in the same branch, since the CLI already lists Home entries. `toggle_group`
  (`pick.rs:148`) must never bulk-tick Others, Trash or Temp entries. Add the root lock badge and "more not shown"
  text left from P4.T1. Show the Overview's `system_notes` (unavailable and failed root groups) in the drawer.
  Reword the drawer's `Reason::Unsupported` text (`reasons.rs`), which still names build caches only.
- Flaky drawer tests (seen 2026-11-28/29, not caused by this work): `worktrees::another_removal_waiting_on_the_daemon_holds_the_next_back`
  and `worktrees::a_worktree_shows_requested_until_the_daemon_has_dropped_it` hit the 10 s wall-clock `tick_until`
  (`window/cleanup_drawer/tests.rs:90`) on a cold, loaded run. Fix with explicit coordination instead of a wall-clock
  race, as AGENTS.md asks; its own task before the branch's PR.
- P3.T2: reuse `remove/local.rs`'s `freed()` (make it `pub(super)`) and drop the copy `target_freed` in
  `cleanup/report.rs`; drop the temporary `allow(dead_code)` on the report items. The `after` snapshot misses
  worktrees the daemon removes later: take it again when the daemon confirms, or say so in the report.
- P3: print an inexact "up to" size (the journal, hard-linked home entries) as "up to", not "≥", in text.rs and the
  drawer.
- P5: take the snap name and revision from struct fields; rerun simulate and showmanual with `env_clear`; rely on the
  fixed `of_release`.

P1.T1 runs before everything. P2.T1 and P4.T1 touch different files and can run in parallel. P3 can run beside P4.
