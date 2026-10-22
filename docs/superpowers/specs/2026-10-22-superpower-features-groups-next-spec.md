# Specification: OFA Next-Gen Superpowers (Groups 1 to 4)

## 1. Overview & Goals
This specification defines the architecture, data models, and integration points for 10 high-value superpower features across 4 distinct groups to elevate OFA as the premier native AI-assisted terminal & multi-agent workspace client:

- **Group 1 (Terminal AI & Error Diagnosis)**:
  1. `Smart Error Auto-Diagnosis & 1-Click Fix`: Automatic stack trace/compiler error detection with 1-click prompt dispatch to AI.
  2. `Natural Language to Shell Query (??)`: Type `?? <query>` or `how to: <query>` in terminal to translate to native shell command with explanation.
  3. `Safe Micro-Checkpoints`: Automatic safety snapshot of worktree state before destructive commands (`git reset --hard`, `rm -rf`, `DROP TABLE`).
- **Group 2 (Multi-Agent War Room & Peer Review)**:
  4. `Agent Live War Room Monitor`: Multi-agent split dashboard tracking real-time status, CPU/memory, active worktree, and mini log tails across running agents.
  5. `Agent Peer-to-Peer Review Loop`: Automatic cross-agent review pipeline where reviewer agent validates diffs and provides automated feedback loops.
- **Group 3 (Local LLM & Enterprise Privacy)**:
  6. `Local LLM Integration (Ollama)`: Direct connection to local Ollama daemon (`http://127.0.0.1:11434`) for 100% offline, zero-token-cost privacy-first coding.
  7. `Secret & API Key Leaks Shield`: Real-time terminal buffer scanner and pre-commit hook detecting AWS, GitHub, OpenAI, and private SSH keys with visual masking.
- **Group 4 (Developer Ergonomics & Productivity)**:
  8. `Port Forwarding & Live Tunnels Dashboard`: Scanning active listening ports (`3000`, `8080`, `5173`) with 1-click in-app browser view and tunnel sharing.
  9. `Floating Mini Scratchpad & Snippets Drawer`: Persistent quick-notes and command snippets drawer draggable directly into terminal panes.
  10. `Mechanical Sound & Ambient Chimes`: Optional mechanical keyboard feedback sounds and pleasant chimes on build pass, test completion, and agent attention.

---

## 2. Technical Architecture & Constraints

### 2.1 Compliance with Repository Guidelines (`AGENTS.md`)
- **Strict 1,000-line ceiling**: Every Rust module will be strictly under 1,000 lines. Tests will be placed in dedicated topic files under `tests/` directories.
- **Non-blocking UI execution**: All port scans, Ollama HTTP queries, process inspection, and secret regex matching run on worker threads or background executors.
- **Error handling**: All crates define typed errors using `thiserror`. No `unwrap()` or `expect()` in production code paths.
- **Internationalization (i18n)**: All user-facing strings registered in `crates/ofa/src/i18n/vi/*.tsv` with `python3 scripts/check-i18n.py` verification.

---

## 3. Detailed Component Design

### Group 1: Terminal AI & Error Diagnosis
- **Module**: `crates/ofa/src/assist/diagnose.rs` & `crates/ofa/src/assist/undo_checkpoint.rs`
- **Data Structures**:
  ```rust
  #[derive(Clone, Debug, PartialEq, Eq)]
  pub enum ErrorKind {
      RustCompiler { code: String, message: String },
      NodeStackTrace { error_name: String, message: String },
      PythonTraceback { exception: String, message: String },
      GitConflict { files: Vec<String> },
      GenericFailure { exit_code: i32 },
  }

  pub struct DiagnosisResult {
      pub kind: ErrorKind,
      pub summary: String,
      pub suggested_prompt: String,
  }
  ```
- **Natural Language Parsing**:
  - Detect lines starting with `?? ` or `how to: ` in semantic input buffer.
  - Transform via prompt to exact shell invocation with a dry-run confirmation chip.
- **Micro-Checkpoint**:
  - Scans user input for destructive triggers: `rm -rf`, `git reset --hard`, `git clean -fd`, `drop database`.
  - Captures quick git diff or commit hash into a stack (`Vec<UndoFrame>`) with 1-click recovery.

### Group 2: Multi-Agent War Room & Peer Review
- **Module**: `crates/ofa/src/orchestrator/war_room.rs` & `crates/ofa/src/orchestrator/peer_review.rs`
- **Data Structures**:
  ```rust
  pub struct WarRoomAgentCard {
      pub agent_id: String,
      pub role: String,
      pub branch: String,
      pub status: String,
      pub recent_logs: Vec<String>,
      pub cpu_percent: f32,
      pub memory_mb: u64,
  }

  pub struct PeerReviewSession {
      pub author_agent: String,
      pub reviewer_agent: String,
      pub diff_summary: String,
      pub status: ReviewStatus,
      pub iterations: u32,
      pub feedback_notes: Vec<String>,
  }
  ```

### Group 3: Local LLM (Ollama) & Secret Shield
- **Module**: `crates/ofa/src/assist/ollama.rs` & `crates/ofa/src/assist/secret_shield.rs`
- **Ollama Client**:
  - Connects to local endpoint `http://127.0.0.1:11434/api/tags` and `/api/chat`.
  - Zero-cloud fallback mode for privacy-conscious developers.
- **Secret Shield**:
  - Regex scanner for known high-risk entropy patterns:
    - AWS: `AKIA[0-9A-Z]{16}`
    - GitHub: `ghp_[A-Za-z0-9_]{36}`
    - OpenAI: `sk-[A-Za-z0-9]{48}`
    - Private Key: `-----BEGIN [A-Z ]*PRIVATE KEY-----`
  - Replaces matches with `[REDACTED_SECRET]` and raises an inline warning badge.

### Group 4: Developer Ergonomics (Ports, Scratchpad, Audio)
- **Module**: `crates/ofa/src/window/ports_dashboard.rs`, `crates/ofa/src/window/scratchpad.rs`, `crates/ofa/src/audio/chimes.rs`
- **Ports Scanner**:
  - Periodically scans TCP sockets on localhost (`/proc/net/tcp` or native socket probes).
  - Flags web server ports (`3000`, `8080`, `5173`, `8000`, `4321`) with instant "Open in Browser" action.
- **Scratchpad**:
  - Lightweight drawer state holding list of named snippets with search and copy/paste shortcut.
- **Audio Chimes**:
  - Subtle audio feedback cues (terminal bell, build success chime, error buzz, agent ready chime).

---

## 4. Verification Plan
1. **Targeted Unit Tests**:
   - `assist::tests::diagnose`: Validate error detection for Rust, Node, Python, Git conflict fixtures.
   - `assist::tests::undo_checkpoint`: Validate destructive command trigger detection and undo stack.
   - `assist::tests::secret_shield`: Validate detection and masking of AWS, GitHub, OpenAI, and Private keys.
   - `assist::tests::ollama`: Validate request payload serialization and response parsing.
   - `orchestrator::tests::war_room`: Validate multi-agent card aggregation and status transitions.
   - `orchestrator::tests::peer_review`: Validate review loop state machine and rejection feedback.
   - `window::tests::ports_dashboard`: Validate port parsing and open actions.
   - `window::tests::scratchpad`: Validate snippet persistence and filtering.
2. **Quality Gates**:
   - `scripts/check-file-size.sh` (< 1,000 lines).
   - `python3 scripts/check-sorted.py`.
   - `python3 scripts/check-i18n.py`.
   - `cargo fmt --all -- --check`.
   - `cargo test -p ofa`.
