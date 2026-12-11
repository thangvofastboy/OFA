# Sheprd vs OFA: feature-gap catalog (2026-12-07)

Upstream: Sheprd `HEAD`, feature commits since the fork with `ofa-main` (812 subjects).
OFA checked by grep over `crates/ofa/src`, `docs/cli.md`, `docs/remote.md`, `android/`.
Status is a grep-level judgement (Have / Partial / Missing), not a code audit. Verify before starting a port.
Size: S < 1 day, M = 1-4 days, L = 1-2 weeks, XL = new crate or service.
"Misfit" refers to OFA rules: native Herdr client, never patch Herdr, no new runtime or service without need, local AppImage + APK builds only, no iOS/macOS/Windows packaging.

## What OFA already has (skip)

Chat from Claude Code transcripts (`chat/`, `claude_session`), orchestrator (GitHub, Linear, GitLab repos), routines (cron), fan-out, dispatch, teleport, pane_move, checkpoints, worktrees + scripts + notes, ports + forwarding, browser tabs + annotation feedback, remote control by phone (LAN/Tailscale, QR pairing, Wake-on-LAN), Android APK (agents, terminal, alerts, TTS read-aloud, snippets, widget, fleet snapshot), usage panel, devices overview, system load, caffeine, notifications + sounds, text shortcuts (`saved_texts`, `Snippets.kt`), CLI over control socket, themes, vi i18n, sessions/share (`remote/share.rs`), cleanup drawer, lessons, personas/company/autopilot, Discord link, Kube/ArgoCD/Grafana, DAP/LSP/editor, devcontainer, databases.

## 1. Chat

| Feature | Status | What it does | Upstream | Size | Depends on | Misfit |
| --- | --- | --- | --- | --- | --- | --- |
| Native chat for non-Claude agents (Codex, pi, Antigravity, Kimi, Muse, OpenCode) via ACP | Missing (OFA chat reads only Claude transcripts) | Run any ACP agent as a native chat | `sheprd-acp`, `sheprd-chat-protocol`, `sheprd-gpui` chat | XL | none | New agent process model; only worth it if user uses non-Claude agents |
| Steer into running turn / queue follow-ups, Send now | Missing | Prompt typed mid-turn is steered or queued with pending bubble | `sheprd-acp`, `sheprd-gpui/chat` | M | ACP-style direct send; OFA types into pane today | Needs Claude-direct input channel |
| Pin your prompt over conversation, "back to latest" button, turn timing line | Partial (`fix/chat-return-button` branch) | Reading aids in the chat | `sheprd-gpui/chat` | S | none | none |
| Tool-call rail: sub-agents, shells, monitors, plan, changed files, timeline view | Missing | Right pane listing running work with stop buttons | `sheprd-gpui/chat`, `sheprd-chat-protocol` | L | transcript parser extended | none |
| Tool calls as readable source and red/green diffs, grouped by program | Missing | Better tool-call rendering | `sheprd-gpui/chat` | M | none | none |
| Mermaid / Graphviz fences, HTML/Luau live components in messages | Missing | Render diagrams and pages inline | `sheprd-gpui/chat` (Moonframe diagram crate) | L | new renderer dep | Luau part misfits (see mods) |
| Image/PDF/video attachments, drag image paste, long paste as .txt, long-message fold | Partial (files paste exists in endpoint) | Chat attachments and previews | `sheprd-gpui/chat` | M | none | PDF/video thumbs add native deps |
| Chat layouts (iMessage, document, cards, OpenCode), message effects (wizz, zap), text sizes | Missing | Cosmetic chat styles | `sheprd-gpui/chat` | M | none | Low value |
| Unsent draft kept across restart + pencil marker; multi-device drafts | Missing | Do not lose composer text | `sheprd-gpui/chat` | S | none | none |
| Switch agent mid-chat with handoff, remember model/thinking per agent, start with agent whose plan has room | Missing | Multi-agent convenience | `sheprd-acp`, `sheprd-usage` | L | ACP agents, usage | Needs non-Claude chat |
| Auto-name chats/workspaces after N round trips; `/resume` earlier session; chat from `chat new --prompt` | Partial (rename hint + `assist` exist) | Naming and resume | `sheprd-gpui`, `sheprd-commands` | S-M | `assist` | none |
| Move terminal Claude agent into chat; open new terminal agents as chats | Have (chat interface switches per pane) | | | | | |
| Chat thread outliving pane (`threads on disk`), page older history | Missing | Durable chat store | `sheprd-session`, `sheprd-chat-protocol` | L | own store | Duplicates Claude's own transcript |
| T3 Code threads as chats | Missing | Read T3 Code threads | `sheprd-t3` | L | none | Only if T3 is used |
| Chat agent MCP servers, system prompt, env vars for chats | Partial (`claude_session` lists MCP) | Configure what a chat agent gets | `sheprd-acp`, `sheprd-mcp` | S | none | none |

## 2. Remote, relay, phone

| Feature | Status | What it does | Upstream | Size | Depends on | Misfit |
| --- | --- | --- | --- | --- | --- | --- |
| Internet relay + end-to-end tunnel (QUIC/WebSocket, signed relay list, listen tokens) | Missing (`docs/remote.md`: "no relay, no TLS") | Reach computer from any network without Tailscale | `sheprd-relay`, `sheprd-tunnel`, `sheprd-relay-directory`, `sheprd-remote` | XL | none | New service; Tailscale already covers a single user |
| Relay deploy (DigitalOcean), relay agent for SSH machines, relay sharing | Missing | Ops around relay | `sheprd-relay-agent`, `sheprd-launcher` | XL | relay | Service + cloud account |
| Push relay: FCM/APNs push, live activities, push test | Missing (Android uses polling `Watcher.kt`/BubbleService) | Alerts when app is closed | `sheprd-push-relay`, `sheprd-apns` | XL | Google FCM project | New hosted service; polling works for one user |
| Read-only session share links (viewer, 15 min to 12 h, viewer count) | Partial (`remote/share.rs` exists) | Share a chat/terminal read-only | `sheprd-share-viewer`, `sheprd-remote` | M | relay for outside LAN | Needs relay to be useful |
| Phone: Herdr/tmux tabs split, zoom, rename, close; workspaces create; chat from phone | Partial (tab rename, terminal, agents exist) | More phone control | `sheprd-remote-control` | M | none | none |
| Phone: PR list, checks, logs, merge, GitHub issues, worktree create/delete | Partial (`PullRequest.kt`, `Changes.kt`) | Dev loop from phone | `sheprd-remote`, `sheprd-github` | M | existing PR api | none |
| Phone: favorites, filter/sort agents, tags, unread dots, section index | Missing (grep `favorite` = 0) | List ergonomics | `sheprd-remote-control` | S-M | none | none |
| Phone: agent asks questions with multiple choices, answer natively, show opening brief | Partial (Reply action in notifications) | Native answer UI | `sheprd-remote-control` | M | chat view | none |
| Phone: voice mode, cloud transcription, voice picker | Partial (`Speak.kt` TTS only) | Talk to agents | `sheprd-gpui` voice, iOS | L | STT provider | Cloud STT adds a key |
| Phone: agents put text on phone clipboard, open screens/notes in app, Luau screens | Missing | Agent -> phone push | `sheprd-remote` | M | none | Luau part misfits |
| Phone: CPU/memory history, computer cores, update computer from phone | Missing | Machine page | `sheprd-usage`, `sheprd-remote` | M | system_load | none |
| Remote daemon auto-restart, request timeout tracing | Missing | Resilience | `sheprd-remote` | S | none | none |
| Pair over Bluetooth, nearby discovery | Missing | LAN-less pairing | `sheprd-nearby` | L | BLE stack | Low value |
| Android client: install shared apps OTA | Missing | | `sheprd-remote` | M | none | niche |
| iOS app, TestFlight, Live Activity | Missing | | iOS | XL | | No iOS |

## 3. Sidebar, overview, navigation

| Feature | Status | What it does | Upstream | Size | Depends on | Misfit |
| --- | --- | --- | --- | --- | --- | --- |
| Favorite agents pinned first, star from pane menu | Missing | Pin agents | `sheprd-gpui/sidebar` | S | none | none |
| Activity bar (workspaces, runs, PRs, issues, Overview, Usage, Changed panel) | Partial (orchestrator tabs, overview exist) | VS Code-like bar | `sheprd-gpui/sidebar` | M | none | Layout churn |
| Security alerts section (Dependabot, vulnerability reports) | Missing | List and start agents on alerts | `sheprd-gpui/security`, `sheprd-github` | M | github token | none |
| Stacked PRs: stack inference, merge stack, restack, merge queue, `pr merge`/`pr queue` | Missing | Stack awareness | `sheprd-github`, `sheprd-commands` | L | GitHub GraphQL | none |
| Dim stale sessions, tag groups, pause all remote hosts, collapse all hosts | Partial (tags exist; no pause/dim) | Sidebar hygiene | `sheprd-gpui/sidebar` | S | none | none |
| Busy progress via `sheprd progress`, creation-origin links | Partial (`progress.rs`) | Agent-reported progress | `sheprd-gpui` | S | none | none |
| Nest workspaces sharing a main checkout, worktree guide lines | Partial | Visual grouping | `sheprd-gpui/sidebar` | S | none | none |
| Command Deck palette upgrade | Partial (`palette/`) | Better palette | `sheprd-gpui/palette` | M | none | Subjective |
| Tab layouts (Curved, Outline, Pills), double-click rename, Ctrl-Tab MRU, undo close tab | Partial (Ctrl-Tab, reopen exist) | Tab polish | `sheprd-gpui` | S each | none | none |
| Tab file locks with deadlock prevention | Missing | Path-scoped locks for parallel agents | `sheprd-session`, `sheprd-core-client` | M | multi-agent | Experimental |
| Overview: reply/answer/clear agents in place, closed agents reopen | Partial | | `sheprd-gpui/overview` | M | none | none |
| Status-bar shelf (+N overflow), device connected count, pending tab ops | Missing | Status bar overflow | `sheprd-gpui` | S | none | none |

## 4. Orchestrator, automations, memory

| Feature | Status | What it does | Upstream | Size | Depends on | Misfit |
| --- | --- | --- | --- | --- | --- | --- |
| Orchestrator PR/issue agents into chat; refusals; recover owned launches; filter review-requested | Partial (service, dispatch, retry exist) | Better dispatch | `sheprd-orchestrator` | M | chat | none |
| Azure DevOps PRs, work items, projects | Missing | ADO provider | `sheprd-orchestrator` | L | none | Only if ADO used |
| GitLab MRs, issue worktrees | Partial (`repo.rs`, teleport) | | `sheprd-orchestrator`, `sheprd-vcs` | M | none | none |
| Beads tasks | Have (6 files) | | | | | |
| Automations daemon (Luau scripts, approved, scheduled, usage_check, per-PR runs) | Partial (OFA `routines` cron + dispatch dialog; no scripts) | Scheduled agents | `sheprd-automation`, `sheprd-automate`, `sheprd-luau` | XL | Luau | OFA routines already cover cron; Luau is a new runtime |
| Repository memory: view/edit/delete, recall in prompts, share across worktrees, block secrets | Partial (`lessons`) | Shared agent memory | `sheprd-memory` | M | lessons | none |
| Agents create worktrees via Sheprd, `sheprd progress`, `sheprd processes` | Partial (CLI exists) | Agent-facing CLI | `sheprd-commands` | S | none | none |
| `sheprd mcp` (MCP server exposing app) | Missing | MCP clients drive the app | `sheprd-mcp` | M | control socket | Fits: thin bridge over control protocol |
| Traces: agent session history, concurrency, per-host | Missing | Session/analytics viewer | `sheprd-traces` | L | none | none |

## 5. Cloud, fleet, machines

| Feature | Status | What it does | Upstream | Size | Depends on | Misfit |
| --- | --- | --- | --- | --- | --- | --- |
| Cloud devices (Docker/Podman, Azure, Fly, Daytona, Coder, boxd, OpenSandbox), image per project | Missing | Provision sandboxes as hosts | `sheprd-backend`, `sheprd-credentials` | XL | none | Large provider matrix; SSH hosts already work |
| Fleet (shared hosts, join, fleet log, updates) | Missing | Multi-computer identity | `sheprd-fleet-ffi`, `sheprd-remote` | XL | relay | Single user |
| Virtual machines (Mac/Linux/Windows KVM) | Missing | Agent-driven VMs | `sheprd-backend` | XL | none | macOS parts misfit |
| Host CPU/mem history, GPU, home disk, Machines page | Partial (`system_load`, disks, GPU in sidebar) | Load history over days | `sheprd-usage` | M | none | none |
| Pause saved device, dedupe hosts, fastest ping route, drag files onto hosts | Missing | Host convenience | `sheprd-gpui` | M | none | none |
| Update Sheprd on SSH hosts, set up all hosts like this one | Missing | Remote maintenance | `sheprd-updater` | M | none | none |
| Tailscale sign-in address offer | Have (tailscale referenced widely) | | | | | |

## 6. Herdr 2 / tmux backends

| Feature | Status | What it does | Upstream | Size | Depends on | Misfit |
| --- | --- | --- | --- | --- | --- | --- |
| Herdr 2 (herdr-core) terminals, native splits, remote hosts, teleport, worktrees | Missing | Second terminal backend | `sheprd-core-client`, `sheprd-session`, `sheprd-gpui` | XL | none | Herdr is never patched; the whole premise is a Herdr-1 client. Skip |
| tmux backend (opt-in), resume after reboot | Missing | Terminals in tmux | `sheprd-tmux`, `sheprd-backend` | XL | none | Rewrites session model; skip |

## 7. Worktrees, teleport, review, Git

| Feature | Status | What it does | Upstream | Size | Depends on | Misfit |
| --- | --- | --- | --- | --- | --- | --- |
| Background worktree creation with progress; choose base branch; `.worktreeinclude` | Missing | Faster, safer creation | `sheprd-vcs`, `sheprd-gpui` | S-M | none | none |
| Create worktree from CLI skipping dialog; open new worktree into agent chat | Partial (`scripts`, dispatch) | | `sheprd-commands` | S | none | none |
| Auto-pull remote Git changes across branches | Missing | Setting | `sheprd-vcs` | S | none | none |
| Details: file counts, commit graph, resizable panes; review viewed files remembered | Partial | | `sheprd-gpui` | M | none | none |
| GitHub Enterprise reads | Partial (`github/token.rs`) | | `sheprd-github` | S | none | none |
| Agents request native PR creation | Missing | | `sheprd-github` | S-M | none | none |

## 8. Ports, browser, editor

| Feature | Status | What it does | Upstream | Size | Depends on | Misfit |
| --- | --- | --- | --- | --- | --- | --- |
| Ports table: sortable, filters, inspector, app/script name, CPU/mem, count badge | Partial (`listening_ports`, `ofa ports`) | | `sheprd-gpui/ports` | M | none | none |
| Browser zoom, X11 page screenshots, remote annotations | Partial (browser exists) | | `sheprd-gpui/browser` | S | none | none |
| Open remote folders in VS Code; VS Code server token from file | Missing | | `sheprd-gpui` | S | none | none |

## 9. i18n, platform, appearance

| Feature | Status | What it does | Upstream | Size | Depends on | Misfit |
| --- | --- | --- | --- | --- | --- | --- |
| Language packs ko/ja/zh, RTL, CJK fallback | Partial (vi + en only) | | `sheprd-i18n` | M per language | none | Single user, skip |
| Linux: attention badge, global HUD (X11), network-change reconnect, Reduce Motion / battery, fonts, D-Bus reveal, uri-list paste, TTS fallback | Partial (`app_badge`, `power`) | Linux polish | `sheprd-gpui` | S-M each | none | Pick network-change reconnect only |
| Edge lighting, status icons animations, Omarchy/Ghostty themes | Partial (theme dir) | | `sheprd-gpui` | S | none | cosmetic |
| System notifications while app is closed | Missing | Background notifier | `sheprd-notify` | L | daemon | New service; Android alerts cover it |
| Windows / macOS features (jump list, taskbar, winget, Mica, Homebrew) | n/a | | | | | No Windows/macOS packaging |
| Moonframe/Luau window, mods | Missing | Scriptable UI | `sheprd-luau`, `sheprd-mods` | XL | Luau runtime | New runtime |
| Demo mode | Partial (20 hits for "demo") | | `sheprd-demo` | S | none | skip |
| Settings redesign (10 panes + search), keep-awake on launch, QA menu | Partial | | `sheprd-gpui/settings` | M | none | none |
| Auto-install updates by default; release notes since installed | Partial (`updater`, `release_notes`) | | `sheprd-updater` | S | none | AppImage only |

## 10. Usage and notifications

| Feature | Status | What it does | Upstream | Size | Depends on | Misfit |
| --- | --- | --- | --- | --- | --- | --- |
| Usage: Antigravity CLI detect, v11 Chromium cookies via Secret Service, Machines page | Partial (`usage/` providers, `cookies.rs`) | | `sheprd-usage` | S-M | none | none |
| Mute notifications per workspace/tab/host | Partial (`mute` hits) | | `sheprd-notify` | S | none | none |
| Terminal-agent finish push says what changed | Missing | Richer alerts | `sheprd-remote` | S | none | none |

## Recommended top 10 (value for one Linux + Android user vs size)

| # | Port | Size | Why |
| --- | --- | --- | --- |
| 1 | Unsent draft kept across restarts (chat + phone) | S | Prevents lost text; no dependencies |
| 2 | Favorite agents pinned first (desktop + APK) | S | Daily-use list ergonomics |
| 3 | Background worktree creation + base-branch choice + `.worktreeinclude` | S-M | Removes a blocking dialog; useful every day |
| 4 | Phone: unread dots, filter/sort agents, agent questions with choices | M | Biggest APK usability gain without new services |
| 5 | Chat rail: sub-agents, shells, plan, changed files, tool diffs | L | Most visible chat gap; parsing Claude transcripts only |
| 6 | `ofa mcp` bridge over the control socket | M | Lets any agent drive OFA; thin over existing CLI |
| 7 | Security alerts section (Dependabot) | M | Reuses GitHub token and orchestrator list |
| 8 | Stacked PRs + `pr merge` / merge queue | L | Matters if the PR flow uses stacks; GraphQL only |
| 9 | Repository memory (view/edit, recall in prompts) on top of `lessons` | M | Agent quality; no new runtime |
| 10 | Phone: PR checks/logs/merge + remote daemon auto-restart | M | Finishes the dev loop from the phone |

Not recommended: Herdr 2, tmux, relay/fleet/cloud/VM, push relay, Luau mods/automations, iOS, Windows/macOS items (new runtime or service, or against OFA rules).
