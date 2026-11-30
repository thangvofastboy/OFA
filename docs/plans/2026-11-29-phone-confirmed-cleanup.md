# Phone: pick and confirm a clean up of the computer

Status: plan reviewed 2026-11-29 (advisor 3 rounds; the round-3 blocker, cancel targeting, fixed as advised)
Path: full (deletes user data on request from another device; changes the remote API and a repo rule)

## Goal and scope

From the Android app, see what the computer's Clean up would remove, tick items, confirm on the phone, and have the
computer remove them with nobody at it. The user chose this on 2026-11-29 over the existing flow, "ask, then confirm
on the computer".

Today that flow exists but is hidden:
- `POST /api/cleanup/ask` (`remote/api.rs:574`) only opens the desktop drawer (`remote/desk.rs:105`).
- It is off unless `allow_cleanup_request = true` is set in `ofa-remote.toml` (`remote/config.rs:84`).
- The phone hides the button when it is off, and shows it only in the load card (`Health.kt:307`).

This deliberately departs from AGENTS.md: "Destructive or outward actions open the app's own dialog ... and the user
confirms there". The departure is opt-in on the computer and limited as below. AGENTS.md gains one sentence naming
the exception with the decision date, in this change, for the user to review.

In scope:
- worktrees of merged PRs
- in-checkout build caches
- Docker dangling images and build-cache prune
- home caches, Trash, old temp files and IDE caches

Out of scope:
- System (root) groups: pkexec needs the password at the computer.
- Docker volumes and stopped containers, which hold data.

The phone lists these out-of-scope groups as "Confirm on the computer" and offers the existing ask. Also out of
scope: iOS, the PWA, and any CLI command that removes.

Depends on `feat/cleanup-more-groups` P2 (home removal) and P3 (report model: `Summary`, `RunSpace`) being merged.

## JSON contract

Fixed before the Android work starts.

`GET /api/cleanup`

Read-only, and never opens or scans anything. The reply:

```json
{
  "setting": "off" | "ask" | "confirm_on_phone",
  "state": <cleanup::State as in control `cleanup status`>,
  "scan": { "id": 42, "window": "<opaque>" } | null,
  "lines": [ { "id": 7, "group": "home", "kind": "dev_cache", "name": "npm", "size": {..},
               "ticked": true, "phone": true } ],
  "more": { "home": 3 },
  "report": { "freed": [ { "group": "home", "size": {..} } ], "skipped": [ { "name": "..", "reason": ".." } ],
              "space": [ { "mount": "/", "before": 1, "after": 2 } ] } | null
}
```

- `id` is the line's index in the drawer's `Listing.items` (`pick.rs:11`).
- `ticked` is the drawer's default tick (`ticked_by_default`).
- `phone` is false for root groups, volumes and containers.
- `more` counts the lines a group truncated.
- At most ~300 lines, matching Overview's caps (`MAX_LINES` 50 per group, 25 for home and system,
  `overview.rs:16-20`).

`POST /api/cleanup/open`

Opens the drawer (which scans) once.

- Allowed when the setting is `ask` or `confirm_on_phone`.
- Under `ask` it is the existing ask: same cooldown, same reply.

`POST /api/cleanup/remove`

- Body: `{ "scan": 42, "window": "<opaque>", "ids": [7, 9] }`, at most 300 ids, well under `MAX_BODY` 8 KiB
  (`remote/http.rs:20`).
- `202 { "started": true, "starts_in": 10 }`.
- `409 { "code": "changed" }`, `409 { "code": "busy" }`, `403 { "code": "not_allowed" }`, `400`.

Compatibility:
- An old phone on a new computer still gets `cleanup_request` in `overview_for` (`api.rs:333`). It is true when the
  setting is not Off, and `/api/cleanup/ask` keeps working under both `ask` and `confirm_on_phone`.
- A new phone on an old computer sees no `setting` (404 on `GET /api/cleanup`) and says "Update OFA on the computer",
  never "turn it on".

## Expected behaviour

- **Setting:** the Remote panel (`remote/panel.rs`) offers "Phone clean up": Off (default), "Ask, confirm here",
  "Pick and confirm on the phone". The last one carries a warning line. Changing it restarts the remote server as
  today (`pump::apply`).
- **Phone, when allowed:** the ⋮ menu and the Overview tab show "Clean up the computer". Opening it sends
  `POST /open` once, then polls `GET` every second while scanning or running.
  - The screen lists lines with sizes and the computer's default ticks.
  - Root, volume and container lines show a lock and "Confirm on the computer".
  - A truncated group says "N more on the computer".
  - Totals are the sum of the ticked lines.
- **Confirm dialog:** item count, total, groups, and "Removed on <computer>; this cannot be undone". The app-lock
  credential is required when the lock is on.
- **Computer:**
  - The drawer shows a 10 s banner "Clean up from <phone name, clipped> starts in N s", with Cancel. A desktop
    notification goes through `crate::notifications` (macOS, Linux; Windows has none and the plan says so).
  - The run then shows the live command line and Cancel, as today.
  - Closing the drawer at the computer cancels, and the phone cannot reopen it by polling, since `GET` never opens.
- **Phone during and after:** shows progress, then the report: freed per group, skipped items with reasons, and free
  space before and after.
- **Stale or switched:** a new scan in any window, or a different active window, gives 409 "The list changed;
  review it again". The phone reloads, and the cooldown slot is given back.

## Design

### Window side (P1.T2a)

- **Scan id:** a process-global `static SCAN_ID: AtomicU64`, bumped when any window's scan completes. The drawer
  keeps its scan id; the window id is its opaque handle. `POST /remove` refuses unless both match the active
  window's current listing.
- **Guarded start:** extract `start_cleanup_from(items: Vec<Item>, origin: Origin)` from `confirm_cleanup_removal_with`
  (`removal.rs:134-152`) with every guard:
  - `removal.is_none()` and no Worktrees stage pending
  - Local origin
  - a live snapshot
  - `Selection::new` with `menu.pr_cache`

  The desktop confirm and the remote path both call it, so a POST during any running stage gets `busy`.
- **Delayed start without a race:**
  - An accepted POST checks every guard, then sets a new `Removal::Pending { device, deadline, ids }`. The countdown
    task is stored in the drawer, so closing the drawer drops it.
  - While Pending, the desktop confirm and a rescan get busy. Cancel, at the computer or from the phone, clears it.
  - At the deadline, `start_cleanup_from` runs again with every guard: scan id still matches, Local origin, a live
    snapshot, and `Selection::new` built then.
  - A failed guard ends in a refusal shown in the drawer and in `GET`.
- **State:** `State::Starting { starts_in, device }` is added (additive; `docs/cli.md`).
- **Audit:** the run summary gets a line with device, time and item labels (not ids, which mean nothing after a
  rescan). Refused POSTs go to `tracing`, rate-limited, and only the latest 20 are kept in the drawer.
- **Mapping:** ids map to `Listing.items[id]`. Any id out of range, a `Target::System`, `Target::Volume` or
  `Target::Container`, or a workspace not offerable refuses the whole request.
- **Read model for `GET`:** `control_cleanup_state` plus a new `PhoneView` built from the listing: lines with id, tick
  and phone flags, `more`, and the report from P3's `Summary` and `RunSpace`. Additive, so the control
  `cleanup status` JSON gains the same `report` field and `docs/cli.md` says so.

### Remote side (P1.T2b, new `remote/cleanup.rs`)

- **Gate:**
  - Factor a `secret_gate` out of `terminal_gate` (`api.rs:657`) without its `allow_terminal` check. Off tailnet and
    loopback the terminal secret is mandatory, and a wrong secret counts toward the lockout.
  - `POST /remove` and `POST /cancel` use it.
  - `GET` answers `{ setting }` before the gate. Lines, state and report come only after the gate, and only under
    `confirm_on_phone`; under off or ask no lines are sent. `overview_for` also carries `phone_cleanup` next to
    `cleanup_request`.
  - `POST /open` keeps ask's rules.
- **Cooldown:**
  - Remove has its own slot (30 s), given back on 409, refusal or busy, like ask's (`api.rs:584-613`).
  - `POST /open` does not consume the slot when the drawer is already open.
  - The phone treats a 429 on `/open` as "just GET".
- **Phone cancel:** `POST /api/cleanup/cancel` with `{ scan, window }`, gated like remove.
  - The handler finds the window by that id among all windows, never the active one.
  - It clears `Pending` only when the scan id matches. Otherwise it answers `409 { "code": "nothing_pending" }`, so
    the phone never shows "cancelled" for a deletion that went ahead.
  - Test: a cancel after the active window changed still clears the original window's `Pending`.
- **Handoff:** to the window through `desk::with_window`, as ask does; no blocking work on the UI thread.
- **Errors:** `remote::cleanup::Error` (thiserror) with a transparent root variant.

### Setting (P1.T1, `remote/config.rs`, `remote/panel.rs`)

- `PhoneCleanup { Off, Ask, ConfirmOnPhone }` (serde snake_case).
- Parsing goes through a raw serde struct holding both `phone_cleanup: Option<PhoneCleanup>` and
  `allow_cleanup_request: Option<bool>`, resolved by `TryFrom` into one `Settings.phone_cleanup` field. Settings then
  compare equal regardless of which key was on disk, so `pump::apply` does not restart for nothing.
  - `phone_cleanup` wins.
  - Otherwise `allow_cleanup_request = true` means Ask.
- `save()` writes:
  - Off as neither key.
  - Ask as `allow_cleanup_request = true`, the old key, so an older OFA still parses it.
  - ConfirmOnPhone as `phone_cleanup = "confirm_on_phone"`, removing the old key.

  Only the new mode breaks a downgrade (`deny_unknown_fields`, `config.rs:54`), and its help text says so.

### Phone (P2)

- `Api.kt`: `cleanup()`, `cleanupOpen()`, `cleanupRemove(scan, window, ids)`. Models are parsed off the main thread
  against the contract above.
- New `CleanupScreen.kt`: Loading, NeedsSecret (reuses the TermSecret prompt), Scanning, Review, Confirm,
  Starting(seconds, with Cancel), Running(command), Report, Refused(reason), Outdated.
  - Polls only while Scanning or Running.
  - Entries in the ⋮ menu and on Overview. `Health.kt` keeps its ask button only for `ask`.
  - The confirm dialog uses `Lock.kt` when the lock is on.
- Strings in `values` and `values-vi`.

### Docs and rule (P3)

- `docs/cli.md`: the remote API endpoints and the new `report` field.
- AGENTS.md, Command Line section, one sentence: "Exception (user decision 2026-11-29): the phone may confirm a clean
  up of user-level groups when the computer's `phone_cleanup` setting is `confirm_on_phone`. Root groups, Docker
  volumes and containers still confirm on the computer."

## Risks

- **Stolen or lost phone:** with the setting on, the token plus the secret off-tailnet can delete caches, Trash and
  temp files.
  - Mitigations: off by default; the phone's app-lock credential; the 10 s cancel window and notification at the
    computer; an audit of every attempt; unpairing revokes; Trash and temp start unticked and keep every recheck.
  - The server cannot verify the phone's lock. Accepted by the user's choice.
- **Wrong item:** prevented by index ids fenced by a global scan id and the window id.
- **Overlapping runs:** prevented by the single guarded start.
- **Downgrade:** see Setting.
- **File size:** `remote/api.rs` delegates to `remote/cleanup.rs`; `removal.rs` (555 lines) stays under the limit
  after the extraction.

## Testing

- **Config:** both-keys precedence, migration from `allow_cleanup_request`, save round-trip without the old key.
- **Window (headless GPUI):**
  - `start_cleanup_from` refusing while a run or Worktrees stage is pending
  - mapping and refusals (out of range, System, Volume)
  - scan id and window mismatch
  - the delayed start and Cancel
  - a desktop confirm during Pending gets busy
  - a rescan or drawer close during Pending means no run
  - guards failing at the deadline end in a refusal
  - the audit bound
- **Remote:**
  - the auth matrix (setting × token × secret × tailnet/LAN × lockout)
  - `GET` never opens
  - `POST /open` cooldown
  - remove cooldown given back on 409
  - body and ids caps
  - compatibility of `overview_for`
- **Android:** JUnit for the parsers against contract fixtures, the tick state, the request body, and the Outdated
  case. Manual on a phone.
- **Gates:** `just format`, `just ci`, `just lint-linux`, `just lint-windows`; `./gradlew testDebugUnitTest
  assembleRelease`.
- **Native QA:** each setting; an unattended run including a merged-PR worktree, confirming the daemon's remove asks
  nobody at the computer; cancel at the computer and from the phone during the 10 s, and at the computer during the
  run; a stale scan; two windows; an old phone; an unpaired phone.

## Open questions

- None blocking. The 10 s delay is a constant; it could become a setting later.

## Phases

| Id | Work | Critical | Worker | Reviewer |
|---|---|---|---|---|
| P1.T1 | `PhoneCleanup` setting, migration, Remote panel | yes (config on disk) | opus high | opus high + advisor |
| P1.T2a | Window side: guarded `start_cleanup_from`, global scan id, PhoneView, Origin::Phone delay and audit | yes (deletes) | opus high | opus high + advisor |
| P1.T2b | `remote/cleanup.rs`: endpoints, secret_gate, cooldowns, compat | yes (network, IPC) | opus high | opus high + advisor |
| P2.T1 | Android Api, models and parsers against the contract, tests | no | sonnet medium | opus medium |
| P2.T2 | Android CleanupScreen, entries, confirm with lock | no | opus medium | opus high |
| P3.T1 | docs/cli.md, AGENTS.md exception sentence | no | sonnet medium | opus medium |

P1.T1 and P1.T2a touch different files and can run in parallel; P1.T2b follows both P1.T1 and P1.T2a.
