# Next-Gen Superpowers (Groups 1, 2, 3) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement advanced developer capabilities across Mobile Remote PWA (Group 1), Agent Orchestration & Interactive Diff (Group 2), and Terminal Native Workspace (Group 3).

**Architecture:** A three-phase implementation rolling out modular client-side PWA developer enhancements, GPUI native visual diff & pipeline orchestration components, and advanced window splitting / timeline buffer scrubbing.

**Tech Stack:** Rust (GPUI, Herdr daemon client), JavaScript / CSS / HTML5 (Remote PWA, WebAuthn, Web Notifications, xterm.js).

**Spec:** `docs/superpowers/specs/2026-10-22-superpower-features-groups-1-2-3-spec.md`

## Global Constraints
- Maximum file size: 1,000 lines per file (`just check-file-size`).
- Keep-sorted markers preserved (`just check-sorted`).
- No blocking I/O on GPUI main thread; use background tasks or channels.
- Zero breaking changes to existing Herdr wire protocol.
- TDD with unit tests verifying each deliverable before moving to the next.

## Review Focus
1. Virtual keyboard interaction on mobile devices with sticky quick bars (prevent viewport jumping).
2. WebAuthn compatibility fallback across browsers without biometric hardware.
3. Terminal buffer performance when scrubbing timeline history.
4. Clean GPUI rendering and state isolation in the Diff viewer.
5. Strict adherence to line count and code style rules in `AGENTS.md`.

---

## Phase 1: Group 1 — Mobile Remote PWA Superpowers

### Task 1.1: Mobile Dev Quick Bar
**Files:**
- Modify: `crates/ofa/assets/remote/index.html`
- Modify: `crates/ofa/assets/remote/app.css`
- Modify: `crates/ofa/assets/remote/app.js`

- [ ] Add `#mobile-quickbar` container into `index.html` above the terminal view or pinned above the virtual keyboard.
- [ ] Add styling in `app.css` with horizontal smooth scroll, glassmorphism backdrop, and tactile button ripple/press feedback.
- [ ] Implement key handlers in `app.js` transmitting raw terminal control sequences:
  - `ESC` (`\x1b`)
  - `Ctrl+C` (`\x03`)
  - `TAB` (`\t`)
  - Pipe `|`, Tilde `~`, Slash `/`, Dash `-`
  - Up Arrow (`\x1b[A`), Down Arrow (`\x1b[B`)
  - Custom snippet chips (`git status`, `cargo test`, `pnpm dev`).
- [ ] Verify manual interaction and test touch event handling without losing focus on `xterm.js`.

### Task 1.2: Terminal Bell, Vibration & Web Push Notifications
**Files:**
- Modify: `crates/ofa/assets/remote/app.js`
- Modify: `crates/ofa/src/remote/terminal.rs`

- [ ] In `terminal.rs`, detect terminal BEL character (`\x07`) or task completion signals and dispatch a WebSocket notification event `{"type": "bell", "title": "OFA Alert", "body": "Task completed or attention required"}`.
- [ ] In `app.js`, subscribe to the event. If Notification permissions are granted, display a native Web Notification and trigger device vibration (`navigator.vibrate([100, 50, 100])`).
- [ ] Provide a toggle switch in the PWA Settings tab to enable/disable notifications.
- [ ] Verify event reception with mock WebSocket payload.

### Task 1.3: Biometric WebAuthn & PIN Screen Lock
**Files:**
- Modify: `crates/ofa/assets/remote/index.html`
- Modify: `crates/ofa/assets/remote/app.css`
- Modify: `crates/ofa/assets/remote/app.js`

- [ ] Add `#lock-screen` overlay in `index.html` with FaceID/TouchID button and 4-digit PIN fallback pad.
- [ ] Add biometric WebAuthn prompt in `app.js` using `PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable()` with graceful fallback to user-set PIN.
- [ ] Store hashed PIN in `localStorage` under `ofa_remote_pin_hash`.
- [ ] Add "Lock Now" button in the PWA header and an auto-lock timeout option (e.g. 5 minutes backgrounded).
- [ ] Verify lock/unlock behavior in browser test.

---

## Phase 2: Group 2 — AI Agent Orchestration & Interactive Control

### Task 2.1: Interactive Code Diff & Approval Viewer
**Files:**
- Create: `crates/ofa/src/orchestrator/view/diff_viewer.rs`
- Modify: `crates/ofa/src/orchestrator/view/mod.rs`
- Test: `crates/ofa/src/orchestrator/view/tests/diff_viewer.rs`

- [ ] Write unit test in `tests/diff_viewer.rs` parsing unified git diff patches into structured file hunks (additions, deletions, unchanged lines).
- [ ] Implement `DiffViewer` GPUI component rendering side-by-side or unified view with syntax line highlights (soft green `#2e7d32` / soft red `#c62828`).
- [ ] Add action toolbar: "Approve Changes", "Reject", "Copy Diff".
- [ ] Hook into the agent execution state in `orchestrator` to display pending changes before committing.
- [ ] Verify test suite passes (`cargo test -p ofa --bin ofa orchestrator::view::tests::diff_viewer`).

### Task 2.2: Agent Workflow Pipelines (Sequential & Chained Execution)
**Files:**
- Create: `crates/ofa/src/orchestrator/pipeline.rs`
- Modify: `crates/ofa/src/orchestrator.rs`
- Test: `crates/ofa/src/orchestrator/tests/pipeline.rs`

- [ ] Define `AgentPipeline` struct with stages (`name`, `agent_type`, `input_artifact`, `output_artifact`).
- [ ] Implement pipeline step transition state machine: `Pending -> Running -> AwaitingReview -> Completed | Failed`.
- [ ] Build visual stage timeline in the Orchestrator UI showing active step status, elapsed time, and logs.
- [ ] Write integration test verifying sequential stage advancement.

### Task 2.3: Voice Input for Agent Prompts
**Files:**
- Modify: `crates/ofa/assets/remote/app.js`
- Modify: `crates/ofa/src/assist/prompt.rs`

- [ ] On Mobile PWA: Add microphone icon to the terminal & agent input box using browser `MediaRecorder` API.
- [ ] Send recorded `.webm`/`.wav` to transcription endpoint or transcribe via Web Speech API where available.
- [ ] In Native OFA: Add keyboard shortcut (`Cmd+Shift+V` / `Ctrl+Shift+V`) to activate voice dictation mode when configured.
- [ ] Verify transcription flow populates the agent prompt buffer.

---

## Phase 3: Group 3 — Terminal Native & Workspace Superpowers

### Task 3.1: Drag & Drop Split Layouts & Workspace Presets
**Files:**
- Modify: `crates/ofa/src/window/tab_strip.rs`
- Modify: `crates/ofa/src/window.rs`
- Modify: `crates/ofa/src/config/layout.rs`
- Test: `crates/ofa/src/window/tests/split_presets.rs`

- [ ] Add preset split actions: `SplitHorizontal`, `SplitVertical`, `SplitGrid2x2`.
- [ ] Add layout preset dropdown / quick actions in the status bar or top window controls.
- [ ] Persist chosen workspace layout to `~/.config/herdr/config-gpui.local.toml`.
- [ ] Verify split pane geometry and focus restoration with unit tests.

### Task 3.2: Terminal Session Replay & Timeline Scrubber
**Files:**
- Create: `crates/ofa/src/remote/timeline.rs`
- Modify: `crates/ofa/src/remote/terminal.rs`
- Test: `crates/ofa/src/remote/tests/timeline.rs`

- [ ] Implement an in-memory bounded ring-buffer capturing terminal snapshots at key intervals or on major screen updates.
- [ ] Add a visual timeline scrubbing bar overlay at the bottom or top of the terminal pane.
- [ ] Dragging the scrubber presents the historical terminal screen read-only without interrupting current interactive process stdin/stdout.
- [ ] Clicking "Return to Live" jumps back to realtime view immediately.

### Task 3.3: AI Command Ghost-Text & Smart Auto-Suggest
**Files:**
- Create: `crates/ofa/src/assist/ghost_suggest.rs`
- Modify: `crates/ofa/src/window/terminal_view.rs`
- Test: `crates/ofa/src/assist/tests/ghost_suggest.rs`

- [ ] Implement lightweight command ranker based on current directory context (detecting `Cargo.toml`, `package.json`, `Makefile`, git status).
- [ ] Render dimmed ghost text trailing the current cursor position in terminal input.
- [ ] Handle `Tab` or `Right Arrow` keybinding to accept suggestion into stdin.
- [ ] Verify performance under rapid typing (debounced at 100ms, non-blocking).

---

## Verification & Acceptance Checklist
- [ ] `bash scripts/check-file-size.sh` passes (< 1,000 lines per file).
- [ ] `python3 scripts/check-sorted.py` passes.
- [ ] `cargo test -p ofa` passes.
- [ ] Tested on Mobile PWA and Native Desktop without regressions.
