# Specification: OFA Next-Gen Superpowers (Groups 1, 2, 3)

**Date:** 2026-10-22  
**Status:** Draft / Proposed  
**Scope:** Mobile Remote PWA (Group 1), Agent Orchestration & Review (Group 2), Terminal Native & Workspace (Group 3).

---

## 1. Context & Motivation

OFA is a native GPUI terminal client and multi-agent orchestrator connecting to local Herdr daemons. It already features a modern liquid-glass interface, multi-theme engine, remote mobile terminal PWA over Tailscale/WebSocket, Discord bridge, and Linear issue tracker.

To elevate OFA into an elite, future-proof AI-assisted engineering cockpit, we are designing and implementing three major feature groups:
1. **Group 1: Mobile Remote PWA Superpowers** (Mobile Dev Quick Bar, Web Push & Bell Alerts, Biometric/PIN Lock).
2. **Group 2: Agent Orchestration & Interactive Control** (Interactive Diff & Approval Viewer, Agent Pipelines/Chained Workflows, Voice Prompting).
3. **Group 3: Terminal Native & Workspace Superpowers** (Drag & Drop Split Layouts & Presets, Session Replay / Timeline Scrubbing, AI Command Ghost-Text).

---

## 2. Technical Architecture & Component Breakdown

### Group 1: Mobile Remote PWA Superpowers
- **Target Files:**
  - `crates/ofa/assets/remote/app.js`
  - `crates/ofa/assets/remote/app.css`
  - `crates/ofa/assets/remote/index.html`
  - `crates/ofa/src/remote/terminal.rs` (WebSocket message handling for bells & alerts)
- **Features:**
  1. **Mobile Dev Quick Bar**:
     - A sticky touch-friendly bar attached right above the mobile software keyboard or at the bottom dock.
     - Keys: `ESC`, `Ctrl+C`, `TAB`, `|`, `~`, `/`, `-`, `↑`, `↓`, `CLEAR`.
     - User-customizable quick action snippets: `git status`, `git diff`, `cargo check`, `npm test`.
  2. **Push Notifications & Terminal Bell**:
     - Support Web Notification API & Vibrate API for terminal bell (`\x07`), task completions, and agent error alerts.
  3. **Biometric WebAuthn / Quick PIN Lock**:
     - Optional security lock screen when opening the PWA, authenticating with TouchID/FaceID (WebAuthn credentials) or a 4-digit PIN stored in localStorage with subtle salt.

---

### Group 2: Agent Orchestration & Interactive Control
- **Target Files:**
  - `crates/ofa/src/orchestrator/view/` (new `diff_viewer.rs`, `pipeline.rs`)
  - `crates/ofa/src/assist/` (voice transcription adapter or external Whisper API integration)
  - `crates/ofa/src/control/protocol/work.rs`
- **Features:**
  1. **Interactive Code Diff & Approval Viewer**:
     - Side-by-side or unified diff widget rendering inside the Orchestrator or as a popup in Native OFA.
     - Displays changed files with line additions (green) and deletions (red).
     - Single-click action buttons: "Approve & Apply", "Reject", "Edit Prompt".
  2. **Agent Pipelines / Chained Workflows**:
     - Capability to define sequential agent stages: e.g., `Planner -> Coder -> Code-Reviewer -> Tester`.
     - Status progression tracked on the timeline with step logs.
  3. **Voice Command to Agent**:
     - Mobile PWA & Native microphone input.
     - Sends audio blob to configured transcription endpoint (e.g. OpenAI Whisper / Local whisper.cpp) and feeds transcribed text straight into the Agent prompt.

---

### Group 3: Terminal Native & Workspace Superpowers
- **Target Files:**
  - `crates/ofa/src/window/` (split pane actions & layouts)
  - `crates/ofa/src/sidebar/` (workspace preset saving)
  - `crates/ofa/src/remote/terminal.rs`
- **Features:**
  1. **Flexible Split Layouts & Saved Presets**:
     - Visual shortcuts and drag-drop affordance to split active pane (Vertical, Horizontal, 2x2 Grid).
     - Presets: "Full Code", "Terminal + Agent Side-by-Side", "Trio Grid", saved to `config.toml`.
  2. **Session Replay / Timeline Scrubbing**:
     - Ring buffer of terminal output frames with a sleek scrubber slider at the bottom/side.
     - Allows dragging back in time to inspect earlier compile outputs without interrupting running interactive TTY processes.
  3. **AI Command Ghost-Text**:
     - Contextual auto-suggest shown in dimmed italic ghost text ahead of the cursor.
     - Based on directory contents, recent commands, and repo tools. Press `Tab` or `Right Arrow` to accept.

---

## 3. Phased Execution Roadmap

- **Phase 1 (Immediate / High Impact):** Group 1 (Mobile Remote PWA Dev Quick Bar, Notifications, Biometric Lock).
- **Phase 2:** Group 2 (Interactive Code Diff Viewer, Pipeline definitions).
- **Phase 3:** Group 3 (Split Layout Presets, Timeline Scrubbing & AI Ghost-Text).
