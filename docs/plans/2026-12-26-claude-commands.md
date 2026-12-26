Status: P1 to P5 done 2026-12-26 (P1 fa5d7414, P2 afeb5302, P3a f931cc13, P3b 8695e667, P3c a7ebcfb3, P4 1b09d257, P5 docs and the AGENTS.md exception); P6 native check by the user is next

# Plan: claude-swap, /mods and /tutien controls on the phone and the PC, typed into the selected tab or host (dispatch item #7)

## What I found
- All three plugins register with `immediate: true`. Claude Code runs them at once, even mid-turn, and nothing reaches the model.
  - claude-swap: `~/.claude/plugins/cache/claude-swap/profile-swap/0.13.1/hooks/register.tsx`, around line 543
  - terminal-polish (/mods): `.../claude-mods/terminal-polish/0.28.0/hooks/register.tsx`, around line 4014
  - tutien: `.../tutien/tutien/0.3.7/hooks/register.ts`, around line 60
  - Typing while `Working` is fine. Typing while `Blocked` would answer the permission or question dialog.
- How the plugins split arguments:
  - claude-swap `toArgv` (register.tsx:87-108) splits on whitespace. A first word in `SUBCOMMANDS` (register.tsx:3) runs that subcommand. One unknown word means `swap <word>`. `import` gathers the remaining words and `--force`.
  - tutien `tokens` (commands.ts:26-28) treats a quoted string as one argument.
  - So a free argument containing spaces, `--force`, a quote or a subcommand word can change which command runs.
- Undocumented claude-swap subcommands seen in swap.js:5199: `api-key`, `secure`, `relogin`, `restore`, `export-config`, `import-config`, `verify`, `dedupe`, `note`, `codex`, `agy`, `opencode`.
- **PC typing:** `window/status_bar.rs` `send_to_agent` sends `send_input(boot, pane, [TextCommit, Enter])` to the focused agent on `selected_endpoint`. `has_model_picker` tests `agent == "claude"`. `claude_drawer/render.rs` hard-codes `/status /compact /clear`.
- **Phone typing:**
  - `/api/terminal/input` (`remote/api/pane.rs` `type_in`) checks `terminal_gate` and takes `pane_id` and `host_id`. It returns `partly_typed` when only part arrives (pane.rs:178).
  - `remote/terminal.rs` `messages()` splits text and Enter, waiting `SUBMIT_DELAY` before Enter.
  - `desk::type_into_on` chooses the endpoint through `endpoint_for(.., Repeated::PreferSelected, ..)`. `Repeated::Refuse` also exists.
- **Phone app:** `Api.typeInto(pane, inputs, secret, hostId)` exists, and `Home.kt:669` aims at a pane and host explicitly. `FeatureDrawer.kt` only has `Claude → Profiles`. The Profile/Mods/Tutien groups do not exist yet.
- **No `ofa` command:** `herdr pane send-text` exists, and AGENTS.md forbids repeating Herdr's CLI.
- **Palette:** it has `Action` (`Native`, `Saved`, …) and `Filter` with a fixed `ALL: [Self; 5]`.

## Design

### 1. Catalog: declared once, in Rust
- New module `crates/ofa/src/claude_commands.rs` plus `claude_commands/{profile.rs, mods.rs, tutien.rs, render.rs, tests.rs}`. Each group file holds one `macro_rules!` table, and the module combines them into `ALL`.
- The module has its own `thiserror` Error with one `#[from]` variant in the root `Error`.
- Each row has:
  - `id`, `group`, `section`
  - `label`: a literal `trk("…")` per row, so the i18n extractor finds it
  - `template`: fixed words plus `{slots}`
  - `slots`: each one Word (from a fixed enum), Number(min..max), ProfileName or Prose(max)
  - `surface`: Inline, PaneInteractive or HostDesktop
  - `idle_only`
- Danger is not stored on the row. It is worked out from the final text (rule 3 below).
- **Argument rules (B1)**, enforced in `render.rs`:
  1. Word and ProfileName must match `^[A-Za-z0-9._-]{1,64}$` and must not start with `-`. They must not be one of the group's subcommand words (claude-swap `SUBCOMMANDS` plus the documented ones, the /mods first words, the /tutien first words), and must not be `--force`. Profile switching is always `/profile swap {name}`, never `/profile {name}`.
  2. Prose (a single line, no control characters, no `"`, at most 200 characters) is allowed only as the last slot of rows marked as prose rows. Each such row starts with a fixed subcommand word: `/mods find`, `/mods rule`, `/mods todo`, `/mods note`, `/tutien persona`. Nothing a user types can come before the subcommand.
  3. Danger is computed from the rendered text's words. Destructive when:
     - the first subcommand word is in `DESTRUCTIVE` for that group, or
     - any word is `--force`, or
     - the text matches `/tutien reset`.
     Spending words get a plain confirm. Everything else is none.
  4. `EXCLUDED` is one list per group of subcommand words that must never be typed: `/profile add-token`, `api-key`, `login`, `relogin`, `secure`, `restore`, `export`, `import-enc`, `export-config`, `import-config`, `sync`, `webhook`, `/tutien dang-nhap`, `khoa-moi`. Every entry is a single word, matched against the text's first subcommand word after the group prefix (`webhook` is excluded whole, which covers `webhook set`). The renderer refuses any text whose subcommand word hits this list, for every row including Custom. A test walks `ALL` against it.
- `DESTRUCTIVE` includes:
  - `/profile delete`, `cleanup --force`, `import`, `upgrade`, `dedupe`, any `--force`
  - `/tutien reset`, `update`, `doi-ten`
  - `/mods undo`, `changelog write`, `update`
- Spending (plain confirm): `/tutien mua`, `luyen-dan`, `uong-dan`.
- `idle_only` (S6): `/mods undo`, `/mods update`, `/mods accounts`, `/profile swap`, `/profile undo`, `/tutien update`. These are refused unless the agent is `Idle` or `Done`.
- **Custom row (B2):** each group has one. The user types the rest of the line. Custom does not apply rule 1's subcommand and leading-`-` bans (it exists to type `/profile delete x` or `--project`); each word must only match the ASCII set `[A-Za-z0-9._-]`, words are split on ASCII space only, and the text is checked against `EXCLUDED`. The set stays ASCII on purpose: JavaScript `\s` in `toArgv`/`tokens` splits on U+FEFF and NBSP while Rust `split_whitespace` does not split on U+FEFF, so a looser set could slip `/profile<U+FEFF>api-key` past `EXCLUDED`. It is always confirmed as destructive and shows the exact text.
- **Surfaces:** HostDesktop rows (`web`, `folder`, `/mods sel`, `/mods copy`, `completion`) are PC-local only. They are left out of the phone's catalog GET and refused for SSH targets. PaneInteractive rows (`/profile pick`, `/mods settings`, `/tutien start`, `/tutien setting`) say "opens in the pane".
- Profile names for the ProfileName slot come from `claude_swap::profiles`, read on a background thread, never on the UI thread. On SSH hosts the slot falls back to a Word. A local profile whose name is outside the ASCII set is listed disabled, with a hint, rather than failing on send.

### 2. One shared target check (S5)
`claude_commands::claude_target(snapshot, pane_id, idle_only) -> Result<(), Refusal>` refuses with `not_claude` (agent is not `"claude"`), `agent_blocked` (`Blocked`), or `agent_busy` (`idle_only` and not `Idle`/`Done`). The palette and the route both call it.

### 3. PC server routes for the phone (`remote/api/claude_commands.rs`, S8)
- Every route calls `terminal_gate` first and `note_input(now)` on success.
- `GET /api/claude/commands?lang=vi`: rows without HostDesktop, labels through `i18n::vietnamese_of` when `lang=vi`, and a `version`.
- `POST /api/claude/commands/preview {id, slots, pane_id, host_id}` (S4):
  - renders the text and checks it against `claude_target`
  - returns `{text, danger, host, tab, token}`. The server keeps a bounded pending table (at most 32 entries, oldest evicted): `token` is 128 random bits, maps to the stored text, pane, host, danger and `idle_only`, expires after 60 s, and is removed when used, so a double tap or a resent request cannot type the command twice
- `POST /api/claude/commands/send {token, confirmed}`:
  - types exactly the previewed text
  - `confirmed: true` is required when danger is not none
  - for confirm and destructive rows `host_id` is required, and the endpoint lookup uses `Repeated::Refuse` (S3)
- New `Backend` method `type_claude_command(pane, host, text, idle_only) -> Result<Value, Failure>`, with a default body returning `Unavailable` for test backends. The app implementation (S2):
  1. In one `with_window`, on the endpoint `endpoint_for` picks, run `claude_target`, then send the words as `TextCommit`.
  2. Sleep `SUBMIT_DELAY` on the HTTP thread, the same split as `remote/terminal.rs` `messages()`.
  3. In a second `with_window`, re-check `claude_target` and send Enter. If that re-check fails, return 500 `partly_typed` with a message saying the command's words are still in Claude's prompt and must be cleared there before pressing Enter; the phone shows that message as an error, not a toast.

### 4. PC UI
- The palette gets `Action::Claude(&'static Row)` and a new `Filter::Claude`. `Filter::ALL` becomes a slice. Typing `/profile`, `/mods` or `/tutien` lists the matching rows.
- A row with slots opens a `dialog_input` form. Confirm and destructive rows open the confirm modal, which shows the exact text, the host and the tab, warns about an unsent draft, and warns if a picker is already open in the pane.
- `send_to_claude_agent` becomes `send_claude_command(row, text)`. It uses `claude_target` and the same words, delay, re-check, Enter sequence through `cx.spawn`. It captures the endpoint id, boot id and pane before typing; the re-check resolves the endpoint by that id (never `selected_endpoint`) and refuses if the boot changed, so a host switch during the delay cannot send Enter to another host. A failed re-check toasts that the words are still in the prompt and must be cleared. Without a focused Claude pane it shows a toast.
- The Claude drawer gains a "Commands" section with three group chips. The existing buttons stay.

### 5. Phone UI
- New `ClaudeCommandsApi.kt` holds the GET, preview and send calls (S8).
- `DrawerGroupKind` gains Profile, Mods and Tutien. Each opens a `ClaudeCommandsSheet` with sections, search and a Custom row.
- Tapping a row with slots opens a form: enum chips, number stepper, word field, or prose field. Then the phone calls preview. If danger is not none, a dialog shows the server's exact text, host and tab (red for destructive) and warns about drafts and open pickers. It also says the PC re-checks the agent just before typing, but a question Claude has only just asked may not have reached the PC yet. Then send.
- Requests send the phone's language in the `X-OFA-Lang` header (`vi` or nothing): the server drops query strings.
- Send replies to handle: `409 stale_preview` (the daemon restarted or the pane moved tab since the preview: preview again), `404 unknown_token` (expired or used), `500 partly_typed` (the words are in Claude's prompt without Enter: tell the user to clear them).
- The target is the focused agent pane and its `hostId`.
- Sends run under `inputs.withLock`. They never go through `Outbox` or `Drafts` and are never retried (S7). On failure, the reply is shown.
- After a PaneInteractive row, the phone switches to the Terminal tab.
- The existing `ProfilesCard` stays.

## Tests
- **Catalog:**
  - unique ids
  - every template's slots match its args
  - templates start with the group prefix
  - no row renders to an `EXCLUDED` command
  - danger is derived correctly
  - membership checks only, no hard-coded counts
- **Renderer:**
  - `delete x`, `x --force`, `a"b`, `a b`, `-x`, a subcommand word used as a name, and Custom `api-key p k` are all refused
  - `/profile swap work` renders
  - prose with a newline, a control character or too much length is refused
- **Target check:** not Claude, Blocked, and `idle_only` while Working.
- **Routes:**
  - no secret gives 403
  - `terminal_disabled` is refused
  - the wrong-key lockout applies
  - non-Claude gives 409
  - send needs a token matching the preview; a token works once (a second send with it is refused), and expires after 60 s
  - destructive without `confirmed` is refused
  - destructive without `host_id` is refused
  - HostDesktop for SSH is refused
  - `partly_typed` when the re-check fails between words and Enter
  - `host_id` routes to the right endpoint (`cross_host.rs` pattern)
- **GPUI headless** (`agent_model_tests.rs` pattern): a palette row types the words, then Enter, into the focused Claude pane, and is refused for a non-Claude pane. A host switch between the words and Enter sends no Enter to the new host.
- **Kotlin:**
  - catalog parse
  - form to preview body
  - confirm required when danger is not none
  - no Outbox use
  - drawer groups shown
- **Native check:** run both apps, including narrow layouts and long Vietnamese labels.

## Risks
- An unsent draft in Claude's prompt merges with the typed text. It can't be detected, so the confirm warns about it.
- An SSH host may lack the plugin or run another version. Claude then answers "unknown command".
- Plugin syntax can drift. The catalog notes the versions it was taken from (claude-swap 0.13.1, terminal-polish 0.28.0, tutien 0.3.7); re-check when they change.
- `/profile swap` on the PC switches every session on that machine.
- The `Blocked` check can only narrow the window, never close it. The PC reads the agent's status from its last daemon snapshot just before the words and again before Enter, but a question Claude has only just asked may not be in that snapshot yet, so Enter could answer it. P4's confirm text (and P3's) says so in plain words.
- One lock (`claude_commands::TypingLock`, an app global) serialises a phone send and a palette send (each from its words to its Enter) with the terminal's ordinary input route (`/api/terminal/input`). The palette only tries it and says another command is being typed when it is held, so the UI thread never waits. Other ways text reaches the pane do not take it: the phone's image and file pastes, other phone routes that type, the desktop keyboard, and other Herdr clients. One of them typing between the words and Enter would be submitted with the command; the confirm's draft warning covers what the user can see. A Words step the app gave up waiting for answers `partly_typed`, as its words may still arrive.
- Herdr reuses pane ids such as `p1` after a restart. The preview records the daemon's boot and the pane's tab, and the words are refused (`stale_preview`) when either has changed.

## Merge order
- P2 merges to develop together with the AGENTS.md exception line from P5: the routes let the phone confirm a destructive command, which AGENTS.md forbids without that line. The coordinator adds the line when P2 lands.

## Phases
| id | files | work | done command | model/effort | reviewer |
|---|---|---|---|---|---|
| P1 | `claude_commands.rs`, `claude_commands/{profile,mods,tutien,render,tests}.rs`, root `error.rs` | catalog tables, slot and argument rules, `EXCLUDED`, `DESTRUCTIVE`, danger, `claude_target`, unit tests | `cargo test -p ofa claude_commands` | Opus / high | Opus |
| P2 | `remote/api/claude_commands.rs`, `remote/api.rs` (routes + Backend method), `remote/desk.rs` (app impl), `remote/tests/claude_commands.rs` | GET, preview, send, token; words, delay, re-check, Enter; gate and host tests | `cargo test -p ofa remote::` | Opus / high | Opus |
| P3 | `palette.rs`, `palette/*`, `window/status_bar.rs`, `window/claude_drawer/render.rs`, i18n vi | palette Claude filter and rows, form, confirm, drawer chips, headless test | `just ci` | Sonnet / medium | Opus |
| P3a (Base: afeb5302) | `palette.rs`, `palette/claude.rs` (new), `palette/activate.rs`, `menu/claude_command.rs` (new), `menu/{page,state,chrome,chrome/keys}.rs`, `remote/desk/claude.rs`, i18n vi | send engine through the desk steps (Pane, Words, timer, Enter), confirm page, `Filter::Claude`, palette rows for rows without slots | focused tests, then `just ci` | Opus / high | Opus |
| P3b (Base: afeb5302) | `menu/claude_command/form.rs` (new), i18n vi | slot form (one input per text slot, choice chips, profile names read in the background), Custom row | focused tests, then `just ci` | Opus / high | Opus |
| P3c (Base: 8695e667) | `window/claude_drawer/commands.rs` (new), `window/claude_drawer/render.rs`, `palette/claude.rs`, `palette/render.rs`, `menu/claude_command/form_render.rs`, i18n vi | drawer "Commands" chips opening the palette on a group; "opens in the pane" on PaneInteractive rows and forms | `just ci` | Sonnet / medium | Opus |
| P4 | `android/.../ClaudeCommandsApi.kt` (new), `ClaudeCommandsSheet.kt` (new), `FeatureDrawer.kt`, strings | drawer groups, sheet, form, preview and confirm, `withLock` send, tests | `cd android && ./gradlew testDebugUnitTest` | Sonnet / medium | Opus |
| P5 | `AGENTS.md`, `docs/` | exception line (below), docs note on the catalog and plugin versions | `just check-sorted` | Haiku / low | Sonnet |
| P6 | none | native check of the PC and phone apps against a local pane and an SSH pane | manual, with screenshots | Sonnet / medium | user |

## No `ofa` command (P5 decision)
AGENTS.md asks for an `ofa` command when a feature adds something an agent could reasonably ask for. This feature adds none, for these reasons:
- Sending a catalog command is typing text into a pane. `herdr pane send-text` already does that, and AGENTS.md forbids an `ofa` command that repeats Herdr's CLI.
- An agent that wants a plugin's commands can read the plugin's own help. The catalog is a curated subset for people choosing from a list, not new state the app holds.
- The rows an agent would most want (`/profile swap`, `/mods update`) are `idle_only`. The calling agent is busy while its own command runs, so typing into its own pane would always be refused. Typing into a sibling pane is an outward action that would need the app's confirm dialog. That is the palette flow the user already opens with `/profile`, `/mods` or `/tutien`.
- `docs/cli.md` and the skill stay unchanged.

## P6 native checks (user)
Run each check against a local Claude pane and a Claude pane on an SSH host. Take screenshots.

PC app:
- [ ] Palette: typing `/profile`, `/mods` or `/tutien` brings up that group's rows (`'/profile ` lists it alone); the **Claude** filter lists all three. Rows read in Vietnamese and English.
- [ ] A row without slots types its text into the focused Claude pane, and it appears in Claude.
- [ ] Form: a number stepper, choice chips, profile-name chips (an unusable name is greyed out), and a one-line note. A bad value shows its error and types nothing.
- [ ] Confirm page: plain for `confirm` rows; red for destructive rows and the Custom row. Shows the host, the tab, the exact text, and the draft warning.
- [ ] Custom row: `delete x` asks in red; `add-token` and `api-key` are refused.
- [ ] Rows marked "opens in the pane" (`/mods todo`, `/profile settings`) say to continue in the pane.
- [ ] Refusals: Claude asking a question gives "waiting for an answer"; an `idle_only` row while Claude works gives "waits until Claude finishes"; a shell pane gives "not running Claude".
- [ ] Claude drawer chips open the palette on that group for the drawer's pane, including when the window shows an SSH host.
- [ ] A narrow window and long Vietnamese labels: no clipping in the form or the confirm page.

Phone app (APK):
- [ ] The left drawer shows the **Profile**, **Mods** and **Tu tiên** groups in distinct tints. Each opens the command sheet for the focused Claude agent.
- [ ] Search ignores Vietnamese marks (`tu tien` finds `Tu tiên` rows).
- [ ] The form validates like the PC. The confirm is red for destructive and Custom rows and names the host, the tab and the exact text.
- [ ] After a send, the phone shows "Typed: …". Rows that open in the pane switch to the Terminal tab.
- [ ] While a send runs, Back and swipe-down do not close the sheet.
- [ ] Drop the network right after Confirm: the phone says the command may have been typed and does not resend.
- [ ] Against an older OFA without the routes, the sheet says the computer needs an update.

## User decisions 2026-12-26
- Custom row on the phone: allowed (user, 2026-12-26), always with the red destructive confirm showing the exact text; secret commands stay excluded.
- Open questions 1 and 2: allowed. The phone may send confirm and destructive catalog commands, and Custom-row commands, to the selected tab, including on SSH hosts. A confirm dialog on the phone must name the host, the tab and the exact text first. Add to AGENTS.md:
  "Exception (user decision 2026-12-26): the phone may confirm typing a destructive claude-swap, /mods or /tutien command, from the catalog or its Custom row, into the selected Claude pane, on this computer or an SSH host, behind the terminal gate; the confirm names the host, the tab and the exact text, and commands that carry secrets stay excluded."
- Questions 3 to 5 keep their defaults:
  - Commands that carry secrets stay out of v1.
  - Typing while the agent is `Working` is allowed, except for `idle_only` rows.
  - The groups are always shown, and plugins are detected only on the PC.

## Critical files
- /home/thangvo/Documents/Project/OFA/crates/ofa/src/claude_commands.rs (new)
- /home/thangvo/Documents/Project/OFA/crates/ofa/src/remote/api/claude_commands.rs (new), /home/thangvo/Documents/Project/OFA/crates/ofa/src/remote/api.rs, /home/thangvo/Documents/Project/OFA/crates/ofa/src/remote/desk.rs
- /home/thangvo/Documents/Project/OFA/crates/ofa/src/window/status_bar.rs, /home/thangvo/Documents/Project/OFA/crates/ofa/src/palette.rs
- /home/thangvo/Documents/Project/OFA/android/app/src/main/java/io/github/thangvofastboy/ofa/remote/FeatureDrawer.kt, ClaudeCommandsApi.kt (new)
