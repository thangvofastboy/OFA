# Sheprd Attribution (Apache License, Version 2.0)

Portions of `ofa` are adapted from Sheprd
(`https://github.com/sheprd-labs/sheprd`), licensed under the Apache License,
Version 2.0, at upstream revision `3689ee169e86`.

## Adapted Modules

- `crates/ofa/src/worktree_scripts/error.rs`: Worktree script error enum (`Error`).
- `crates/ofa/src/chat/drafts.rs`: Persistent unsent chat drafts store, bounds, and debounced persistence.
- `crates/ofa/src/agent_favorites.rs` and `crates/ofa/src/sidebar/favorites.rs`: Pinned favorite agents store, boot-drop policy, and stable partition.
- `crates/ofa/src/agent_prompt.rs` and `crates/ofa/src/remote/api/prompt.rs`: Terminal numbered menu parser, question verification/input plan, and remote prompt endpoints (`sheprd-client/src/herdr/prompt.rs` and `sheprd-remote-control/src/web/prompt.rs`).
- `crates/ofa/src/mcp/` and `crates/ofa/src/control/server/relay.rs`: Stdio JSON-RPC MCP server, bounded line framing, tool table dispatch, `ofa mcp config`, and `[features] mcp` relay gating (`sheprd-mcp` and `sheprd-gpui/src/mcp/`).
- `crates/ofa/src/github/check_log.rs`: Bounded GitHub Actions job log tail fetch, HTTPS redirect token isolation, and log sanitization/excerpts (`sheprd-github/src/check_log.rs`).
- `crates/ofa/src/remote/watchdog.rs`: Deterministic phone-server listener watchdog with startup grace, pause while pairing panel is open, exponential backoff, and restart cap.
- `crates/ofa/src/lessons/safety.rs` and `crates/ofa/src/lessons.rs`: Lesson kinds (`Kind`), prompt-injection/secret safety filter (`Unsafe`), pinning, and read-modify-write tab editing (`sheprd-memory`).
- `crates/ofa/src/security/`: Dependabot GraphQL security alerts model, bounded parsing, REST hidden-repo probe, orchestrator Security tab, and `ofa security` (`sheprd-gpui/src/security`).
- `crates/ofa/src/claude_session/activity.rs`, `crates/ofa/src/window/claude_drawer/activity.rs`, and `crates/ofa/src/chat/diff.rs`: Claude drawer plan/sub-agent/shell/changed-file rail sections, `ofa claude activity`, and bounded red/green tool diffs.
- `crates/ofa/src/menu/pr_queue.rs` and merge queue tracking in `crates/ofa/src/pull_request/`: `ofa pr merge`, `ofa pr queue`, `enqueuePullRequest`, and `queued` sidebar badges.
- `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/Drafts.kt` and `Favorites.kt`: Mobile draft persistence and pending favorite overlay patterns.

## Upstream `NOTICE` (Verbatim)

```text
Sheprd
Copyright 2026 Fabien Penso

This product includes software developed as part of the Sheprd project (formerly Herdr UI),
licensed under the Apache License, Version 2.0. The full license text is in
LICENSE at the root of this repository.

Portions of crates/sheprd-protocol are adapted from Herdr
(https://github.com/herdrdev/herdr), also licensed under Apache-2.0. The
adapted files, the upstream revision they came from, and the modifications
made to them are recorded in crates/sheprd-protocol/NOTICE.md. No upstream
NOTICE file was present at the revision used.

The native GitHub integration's Arbor references and attribution are recorded
in crates/sheprd-gpui/GITHUB-NOTICE.md.

The shared settings schema, defaults, theme palettes, and status indicators in
crates/sheprd-gpui/src/herdr_settings.rs, src/herdr_settings/, and src/sidebar/agents.rs
are adapted from Herdr (https://github.com/herdrdev/herdr), Apache-2.0,
revision 8ac9542757292f7a8d42a2d532bc6a8a33c7ffce: src/config/{model,sound,theme}.rs,
src/app/{state,mod}.rs, and src/client/shell.rs. Adaptations include native RGB
palette projection, bounded parsing, conflict-aware atomic persistence, and
GPUI indicator rendering. No upstream NOTICE file was present at that revision.

The notification policy and bundled audio assets adapted or copied from Herdr
are attributed in crates/sheprd-gpui/SOUND-NOTICE.md (Apache-2.0).
Specifically, assets/sounds/done.mp3 and assets/sounds/request.mp3 are unmodified
copies from https://github.com/herdrdev/herdr at revision
8ac9542757292f7a8d42a2d532bc6a8a33c7ffce. The sound configuration, notification
validation/timing policy, and system-player selection are adapted from that
revision, with bounded workers, native focus, and cancellation added. No upstream
NOTICE or separate audio license was present; the root Apache-2.0 license applies.

The canonical paw in assets/icons/sheprd-avatar.svg and its derived application
icons, platform catalogs, installer artwork, and social cards are original Sheprd
artwork, licensed under Apache-2.0. assets/icons/README.md records their sources
and generation. Worktree variants use a berry-red background to identify
development builds made from linked Git worktrees.

Historical screenshots and earlier artwork may show the former ram icon,
adapted from Herdr's Apache-2.0 logo:
https://github.com/herdrdev/herdr/blob/HEAD/assets/logo.svg
That adaptation placed the ram and terminal prompt on an ivory tile, with
modified scaling, placement, and flat coloring. This attribution
continues to apply to those historical depictions, not to the original paw.

The built-in theme files in assets/themes/ are unmodified copies from
iTerm2-Color-Schemes (https://github.com/mbadolato/iTerm2-Color-Schemes),
Copyright (c) 2011 to Present Mark Badolato, MIT License; each theme's
copyright belongs to its author. crates/sheprd-gpui/THEMES-NOTICE.md has the
revision and the full license text.

The icons assets/icons/vscode.svg, error.svg, and pass.svg are Codicons,
Copyright (c) Microsoft Corporation, from
https://github.com/microsoft/vscode-codicons at revision
6b53088f5c55bce7107fb579765364f59cd4ad5d, unchanged, and licensed under
CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/legalcode);
assets/icons/LICENSE-codicons has the details. Visual Studio Code and its icon
are trademarks of Microsoft Corporation, which does not make or endorse this
app.

The sidebar agent icons in assets/icons named agent-pi.svg, agent-claude.svg,
agent-codex.svg (OpenAI mark), agent-gemini.svg, agent-cursor.svg,
agent-devin.svg, agent-agy.svg (Antigravity), agent-cline.svg,
agent-mastracode.svg (Mastra), agent-opencode.svg, agent-copilot.svg,
agent-kimi.svg, agent-kiro.svg, agent-amp.svg, agent-grok.svg,
agent-hermes.svg (Hermes Agent), agent-kilo.svg (Kilo Code),
agent-qodercli.svg (Qoder), agent-qwen.svg, and agent-muse.svg (Meta mark)
are from
https://github.com/lobehub/lobe-icons/tree/master/packages/static-svg/icons
(the agents added later at revision 79b551cf26aab9ea4ac701fb807160950a5b860f,
and agent-muse.svg at revision bcdb7c82792a854c2967f7328e11a30205ea584d);
assets/icons/README.md lists the source file for each.
SVG wrappers were simplified and dimensions set to 24px; paths are unchanged.
Brand marks identify their respective products and remain their owners' trademarks.
The lettermarks agent-omp.svg, agent-droid.svg, agent-letta.svg, and
agent-maki.svg are original artwork, not those products' logos.

MIT License

Copyright (c) 2023 LobeHub

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
