# Implementation Plan: Next-Gen Superpowers (Groups 1 to 4)

## Architecture & Phasing
This plan details the step-by-step implementation of all 10 features across 4 groups.
Every phase is independent, strictly under the 1,000-line ceiling, and verified with deterministic unit tests.

---

### Phase 1: Group 1 — Terminal Copilot & Error Diagnosis
- **Task 1.1**: Create `crates/ofa/src/assist/diagnose.rs`:
  - `ErrorDiagnosisEngine`: Pattern matchers for Rust (`E\d{4}`), Node (`TypeError`, `ReferenceError`), Python (`Traceback`), and Git (`CONFLICT (content)`).
  - `NaturalLanguageQuery`: Parser for `?? <prompt>` and `how to: <prompt>` with suggested command generation.
- **Task 1.2**: Create `crates/ofa/src/assist/undo_checkpoint.rs`:
  - `MicroCheckpointManager`: Identifies destructive commands (`rm -rf`, `git reset --hard`) and maintains rollback states.
- **Task 1.3**: Add unit tests:
  - `crates/ofa/src/assist/tests/diagnose.rs`
  - `crates/ofa/src/assist/tests/undo_checkpoint.rs`
  - Export in `crates/ofa/src/assist.rs`.

---

### Phase 2: Group 2 — Multi-Agent War Room & Peer Review
- **Task 2.1**: Create `crates/ofa/src/orchestrator/war_room.rs`:
  - `WarRoomMonitor`: Aggregates active agents, worktrees, branches, status, CPU/mem estimates, and recent log outputs.
- **Task 2.2**: Create `crates/ofa/src/orchestrator/peer_review.rs`:
  - `PeerReviewEngine`: Manages author-reviewer handoff loop, review status (`Pending`, `Approved`, `ChangesRequested`), iteration counters, and feedback notes.
- **Task 2.3**: Add unit tests:
  - `crates/ofa/src/orchestrator/tests/war_room.rs`
  - `crates/ofa/src/orchestrator/tests/peer_review.rs`
  - Export in `crates/ofa/src/orchestrator.rs`.

---

### Phase 3: Group 3 — Local LLM (Ollama) & Secret Shield
- **Task 3.1**: Create `crates/ofa/src/assist/ollama.rs`:
  - `OllamaClient`: Local REST client for `http://127.0.0.1:11434`, tag listing, chat request payload format.
- **Task 3.2**: Create `crates/ofa/src/assist/secret_shield.rs`:
  - `SecretShield`: High-entropy regex detector for AWS access keys, GitHub PATs, OpenAI keys, SSH private keys. Masks sensitive substrings with `[REDACTED_SECRET]`.
- **Task 3.3**: Add unit tests:
  - `crates/ofa/src/assist/tests/ollama.rs`
  - `crates/ofa/src/assist/tests/secret_shield.rs`
  - Export in `crates/ofa/src/assist.rs`.

---

### Phase 4: Group 4 — Developer Ergonomics (Ports, Scratchpad, Audio)
- **Task 4.1**: Create `crates/ofa/src/window/ports_dashboard.rs`:
  - `PortsScanner`: Scans listening TCP ports (`3000`, `8080`, `5173`, etc.) and formats quick-actions (Open browser, copy URL).
- **Task 4.2**: Create `crates/ofa/src/window/scratchpad.rs`:
  - `ScratchpadStore`: Stores persistent developer snippets with tags and search filtering.
- **Task 4.3**: Create `crates/ofa/src/audio/chimes.rs`:
  - `AudioCue`: Event enum for build pass, build fail, bell, agent attention.
- **Task 4.4**: Add unit tests:
  - `crates/ofa/src/window/tests/ports_dashboard.rs`
  - `crates/ofa/src/window/tests/scratchpad.rs`
  - `crates/ofa/src/audio/tests.rs`

---

### Phase 5: Documentation, Quality Gates & Verification
- **Task 5.1**: Update `docs/user-guide.md` and in-app `crates/ofa/src/user_guide_window.rs` with the new features.
- **Task 5.2**: Update `README.md`.
- **Task 5.3**: Run `bash scripts/check-file-size.sh`, `python3 scripts/check-sorted.py`, `python3 scripts/check-i18n.py`, `cargo fmt`, and `cargo test -p ofa`.
