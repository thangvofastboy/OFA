# Default view setting: Terminal, Chat or IDE

Status: plan reviewed 2026-12-07 (advisor round 1; fixes below override the sections above)
Path: full (config value added)
Branch: feat/default-view from develop, after P1 (feat/chat-drafts) merges (both edit `chat.rs`).

## Goal

The user picks the window's default look in one setting with three independent
options, default **Terminal**:

| `interface` | Label (en / vi) | Chrome | Claude Code panes |
|---|---|---|---|
| `terminal` (default) | Terminal / Terminal | terminal style (monospace, cell tabs) | terminal |
| `app` | Chat / Trò chuyện | app style (UI font, rounded tabs) | open as chat (today's `app`) |
| `ide` (new) | IDE / IDE | app style | terminal; the "Chat" button over the terminal turns one into a chat |

Smallest change: extend the existing `Interface` enum (`config.rs:258`) with a
third value instead of adding a second setting. Existing `interface = "app"`
configs keep today's behaviour; an older OFA reading `ide` falls back as it does
for any invalid value (check: config load reports it and uses the default).

Non-goals: turning IDE mode (file tree, `Ctrl+Shift+E`) on automatically; a
phone setting.

## Behaviour

- Settings › General › Interface row: three segments Terminal / Chat / IDE
  (vi: Terminal / Trò chuyện / IDE). `ofa config set interface ide` works via
  the generic `config set`.
- `ide`: chrome identical to `app`; a Claude pane shows its terminal; the
  existing button over the terminal (`chat/render.rs:274`) shows it as a chat
  for the session, and the chat's own "terminal" button turns it back.
- `app`: unchanged (chat by default, per-pane button back to terminal).
- `terminal`: unchanged (no chat).
- Quick switch (`preferences.rs:59`, `Interface::other`): Terminal -> Chat ->
  IDE -> Terminal (cycle).

## Changes

1. `config.rs` (996 lines): add `Ide` to `Interface` (+3 lines). To stay under
   1000, move `Interface` and its impl (`config.rs:256-281`) to
   `config/interface.rs` with a `pub use` (same path `crate::config::Interface`).
   `is_app()` stays "app chrome" (true for `App` and `Ide`); add
   `chat_by_default()` (true only for `App`); `other()` cycles three values.
2. `config/preferences.rs:537`: map `Interface::Ide => "ide"`; round-trip test.
3. `settings_window/pages/general.rs:99-116`: third segment; vi strings.
4. `chat.rs`: today `chat_target` requires `interface == App` and
   `chats.terminal` holds panes switched *to* terminal. Replace `terminal` with
   `switched: HashSet<Key>` = panes toggled away from the interface's default.
   A Claude pane shows as chat iff `is_app()` and
   `chat_by_default() != switched.contains(&key)`. `chat_left` (the button to
   show a chat) returns the focused tab's Claude pane currently showing its
   terminal under app chrome (from the snapshot, as `chat_target` finds it),
   not from the set. `show_chat_terminal` and the button handler
   (`chat/render.rs:287`) toggle membership in `switched`. `answering` unchanged.
5. Every other `Interface::App` / `is_app` use (window/app_chrome, tab_strip,
   tests): chrome checks use `is_app()`, so `Ide` gets app chrome; equality
   checks `== Interface::App` that mean chrome must become `is_app()`.
6. `control/client/local/diagnostics.rs`: `interface` is already a plain-choice
   key. Docs: `docs/user-guide.md` interface paragraph, `docs/cli.md` example.

## Tests

- `config/tests/interface.rs`: parse `ide`; default Terminal; `other()` cycles.
- Preferences round trip for `ide`.
- `chat/tests/interface_ide.rs` (headless): under `ide` a Claude pane is not a
  chat, `chat_left` finds it, the button shows it, the chat's button returns
  it; under `app` existing tests still pass.
- Chrome under `ide` equals `app` (extend `window/tests/app_chrome.rs` or
  `tab_strip/tests/app_tabs.rs` with one `ide` case).
- Settings row renders (settings search test).

## Risks

- An older OFA reading `interface = "ide"`: falls back to default with a
  config diagnostic; acceptable.
- Missed `== Interface::App` that meant chrome: grep all and convert.

## Phases

One phase, sequential (shared files), main session works, one opus-high review.
| Task | Files | Critical |
|---|---|---|
| P1.T1 | config/interface.rs split + Ide + preferences + config tests | yes (config value) |
| P1.T2 | chat.rs, chat/render.rs, chat/tests/interface_ide.rs, other Interface::App uses | no |
| P1.T3 | settings row, i18n, docs | no |

## Advisor round 1 fixes (override the sections above)

1. Older OFA meeting `interface = "ide"`: `Settings` is one serde pass
   (`config.rs:818`), so the whole GUI config fails to parse and defaults are
   used (fonts, theme, keybindings). Accepted knowingly (local AppImage, no
   downgrade path); say it in the user guide. No lenient parser.
2. Chat state: `HashMap<Key, bool>` ("wants chat") replaces `chats.terminal`.
   One helper finds the focused tab's Claude `Target` (remote, cwd, snapshot
   guards as `chat_target` has today), ignoring the map and `answering`.
   - shows as chat iff `is_app()` and `map.get(key).copied().unwrap_or(chat_by_default())`
     and not answering;
   - `chat_left` = that target when it shows its terminal, is not answering,
     and `chats.shown` is empty;
   - `show_chat_terminal` sets `false`, the Chat button sets `true`.
   Switching between `app` and `ide` then leaves hand-switched panes alone.
3. Also update: `controls.rs:570`, `menus.rs:313` label "Switch Interface
   (Terminal / App)" and `i18n/vi/menu.tsv:449`; `general.rs:101` description
   and `i18n/vi/settings.tsv:659`; stale `chat.rs:1` doc; `docs/user-guide.md:167`
   (also: the Chat option is written `app`; `chat` stays invalid).
4. Tests to update: `chat/tests.rs:182` (`chats.terminal.remove`),
   `config/tests/interface.rs:28` (`other()` now cycles), the loop in
   `config/preferences/tests.rs:189` gains `Ide`. No settings catalog entry
   exists for this row; nothing to add there.
