# Linear integration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let OFA search Linear issues, change an issue's status, create an issue, find related issues with Claude Code, and dispatch an issue to an agent, all from the orchestrator view.

**Architecture:** A new `linear` error enum and bounded client extend the read-only reader in `orchestrator/linear.rs`. Writes and AI calls run on background workers and return through the orchestrator's existing channel. The key is stored in the OS keyring and read from `LINEAR_API_KEY` when set. The UI adds a search field and action buttons to Linear rows and the detail panel.

**Tech Stack:** Rust, `ureq`, `serde_json`, `secrecy`, `zeroize`, the keyring store used by GitHub, the `claude` CLI run with `-p`.

**Spec:** `docs/superpowers/specs/2026-10-20-linear-integration-design.md`

## Global Constraints

- The key never appears in a config file, log, error message, or the orchestrator database.
- Every write to Linear asks the user for confirmation first.
- An AI result never triggers a write.
- The UI thread never waits on the network or on `claude`.
- Linear requests are bounded: 4 MiB response limit (`LIMIT`), 30 s timeout (`TIMEOUT`), 2,000 issues per listing (`MAX_OPEN`).
- No file may exceed 1,000 lines. Test bodies stay out of production files.
- New dependency versions go in `[workspace.dependencies]`.

## Review Focus

1. A Linear key with a trailing newline or space: trimmed before use. Owned by Task 1.
2. A team with no workflow state of the requested kind: status change refused with a message, never guessed. Owned by Task 3.
3. Keyring unavailable (headless Linux): save refused, error names `LINEAR_API_KEY`, nothing written to disk. Owned by Task 2.
4. `claude` missing or not signed in: AI buttons disabled, no spawn attempt. Owned by Task 6.
5. AI output that is not the expected JSON: treated as no answer, no action. Owned by Task 6.

---

### Task 1: Key resolution

**Files:**
- Modify: `crates/ofa/src/orchestrator/linear.rs`
- Test: `crates/ofa/src/orchestrator/tests/linear.rs`

**Interfaces:**
- Consumes: `linear::valid(&str) -> Option<SecretString>` (existing).
- Produces: `pub(crate) fn resolve_key_from(env: Option<String>, stored: Option<SecretString>) -> Option<SecretString>`. The trimmed environment value wins when valid; otherwise `stored`. Used by Tasks 2, 3, 4.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn environment_key_wins_over_stored_key() {
    let stored = valid("stored-key");
    let resolved = resolve_key_from(Some("env-key".into()), stored);
    assert_eq!(resolved.expect("key").expose_secret(), "env-key");
}

#[test]
fn stored_key_is_used_when_environment_is_blank() {
    let resolved = resolve_key_from(Some("  ".into()), valid("stored-key"));
    assert_eq!(resolved.expect("key").expose_secret(), "stored-key");
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test --locked -p ofa environment_key_wins`
Expected: FAIL, `resolve_key_from` not found.

- [ ] **Step 3: Implement `resolve_key_from`**

Trim `env`, pass it through `valid`, return it if present, else return `stored`.

- [ ] **Step 4: Run to verify pass**

Run: `cargo test --locked -p ofa linear::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/ofa/src/orchestrator/linear.rs crates/ofa/src/orchestrator/tests/linear.rs
git commit -m "feat: resolve the Linear key from the environment or the stored key"
```

---

### Task 2: Key storage in the OS keyring

**Files:**
- Create: `crates/ofa/src/linear_key.rs`
- Test: `crates/ofa/src/linear_key/tests.rs`
- Modify: `crates/ofa/src/main.rs` (module declaration only)

**Interfaces:**
- Consumes: `linear::valid` (Task 1); the keyring crate already used by `github/store.rs`.
- Produces: `pub(crate) fn load() -> Result<Option<SecretString>, Error>`, `pub(crate) fn save(key: &str) -> Result<(), Error>`, `pub(crate) fn clear() -> Result<(), Error>`, and `pub(crate) enum Error { KeyringUnavailable(#[source] keyring::Error), Invalid }`. `KeyringUnavailable` displays `the system keyring is unavailable; set LINEAR_API_KEY instead`. Derive `thiserror::Error`.

- [ ] **Step 1: Write the failing test**: `save` then `load` returns the same key; `save("bad key")` returns `Error::Invalid`; `load` with no entry returns `Ok(None)`. Use the mock backend the GitHub store tests use.
- [ ] **Step 2: Run to verify failure**: `cargo test --locked -p ofa linear_key` — Expected: FAIL, module missing.
- [ ] **Step 3: Implement** with service and account names as named constants. Map keyring failures to `KeyringUnavailable`. Never format the key into an error.
- [ ] **Step 4: Run to verify pass**: Expected: PASS.
- [ ] **Step 5: Commit**: `git commit -m "feat: store the Linear key in the system keyring"`

---

### Task 3: Linear client: search, workflow states, create, status change

**Files:**
- Create: `crates/ofa/src/orchestrator/linear/write.rs`
- Modify: `crates/ofa/src/orchestrator/linear.rs` (declare `mod write;`, re-export; add error variants)
- Test: `crates/ofa/src/orchestrator/tests/linear_write.rs`

**Interfaces:**
- Consumes: `resolve_key_from` (Task 1); `ENDPOINT`, `TIMEOUT`, `LIMIT` (existing).
- Produces:
  - `pub(crate) fn search(key: &SecretString, team: &str, text: &str, include_closed: bool) -> Result<Vec<Item>, Error>`. `include_closed` true for "find related".
  - `pub(crate) fn workflow_states(key: &SecretString, team: &str) -> Result<Vec<WorkflowState>, Error>` with `pub(crate) struct WorkflowState { pub id: String, pub name: String, pub kind: String }`.
  - `pub(crate) fn create_issue(key: &SecretString, team_id: &str, title: &str, description: Option<&str>) -> Result<Created, Error>` with `pub(crate) struct Created { pub identifier: String, pub url: String }`.
  - `pub(crate) fn set_state(key: &SecretString, issue_id: &str, state_id: &str) -> Result<(), Error>`.
  - New `linear::Error` variants: `NoWorkflowState(String)` (names the missing kind), `Empty` (blank title).

- [ ] **Step 1: Write failing tests** against the local HTTP stub the existing Linear tests use:
  - `search` returns the stub's issues mapped to `Item`.
  - `workflow_states` maps the GraphQL `states.nodes` to `WorkflowState`.
  - `create_issue` with a blank title returns `Error::Empty` and sends no request.
  - `set_state` for a kind absent from the team returns `NoWorkflowState`.
- [ ] **Step 2: Run to verify failure**: `cargo test --locked -p ofa linear_write` — Expected: FAIL.
- [ ] **Step 3: Implement.** Queries are `const &str` like the existing `QUERY`. Responses pass the existing `LIMIT` check. Resolve the team by key, then read `states` from it.
- [ ] **Step 4: Run to verify pass**: Expected: PASS.
- [ ] **Step 5: Commit**: `git commit -m "feat: search, create, and change status of Linear issues"`

---

### Task 4: Background worker for Linear actions

**Files:**
- Create: `crates/ofa/src/orchestrator/linear/worker.rs`
- Test: `crates/ofa/src/orchestrator/tests/linear_worker.rs`
- Modify: `crates/ofa/src/orchestrator/service.rs` (one new `Command` variant and result variant only)

**Interfaces:**
- Consumes: `search`, `workflow_states`, `create_issue`, `set_state` (Task 3); the orchestrator's existing channel.
- Produces: `pub(crate) enum LinearJob { Search { .. }, Create { .. }, SetState { .. } }` and `pub(crate) enum LinearOutcome { Found(Vec<Item>), Created(Created), StateChanged, Failed(linear::Error) }`. Each job runs on its own thread and sends exactly one outcome. A dropped receiver does not block the thread.

- [ ] **Step 1: Write failing tests**: a job sends one outcome; a failing job sends `Failed` and does not panic; a dropped receiver returns promptly.
- [ ] **Step 2: Run to verify failure**: `cargo test --locked -p ofa linear_worker` — Expected: FAIL.
- [ ] **Step 3: Implement** with `std::thread::spawn`. No `unwrap` or `expect` in production code.
- [ ] **Step 4: Run to verify pass**: Expected: PASS.
- [ ] **Step 5: Commit**: `git commit -m "feat: run Linear actions on a background worker"`

---

### Task 5: Confirmation gate for writes

**Files:**
- Create: `crates/ofa/src/orchestrator/linear/confirm.rs`
- Test: `crates/ofa/src/orchestrator/tests/linear_confirm.rs`

**Interfaces:**
- Consumes: `LinearJob` (Task 4).
- Produces: `pub(crate) struct PendingWrite { job: LinearJob, pub(crate) summary: String }`, `pub(crate) fn request(job: LinearJob) -> PendingWrite`, and `pub(crate) fn confirm(pending: PendingWrite) -> LinearJob`. `request` for a write job produces a `PendingWrite`; `Search` is returned directly with no confirmation.

- [ ] **Step 1: Write failing test**: a `SetState` passed through `request` yields a `PendingWrite` whose `job` is not sent until `confirm` is called; `Search` needs no `PendingWrite`.
- [ ] **Step 2: Run to verify failure**: `cargo test --locked -p ofa linear_confirm` — Expected: FAIL.
- [ ] **Step 3: Implement.** The only path from a write to the worker is `confirm`.
- [ ] **Step 4: Run to verify pass**: Expected: PASS.
- [ ] **Step 5: Commit**: `git commit -m "feat: require confirmation before any Linear write"`

---

### Task 6: AI helper through the Claude Code session

**Files:**
- Create: `crates/ofa/src/orchestrator/linear/ai.rs`
- Test: `crates/ofa/src/orchestrator/tests/linear_ai.rs`

**Interfaces:**
- Consumes: `Item` (existing orchestrator model).
- Produces:
  - `pub(crate) fn available() -> bool` — `claude --version` exits 0; cached for the session.
  - `pub(crate) fn related(items: &[Item], focus: &Item) -> Result<Vec<String>, Error>` — identifiers from the shortlist.
  - `pub(crate) fn brief(focus: &Item) -> Result<String, Error>`.
  - `Error::NoAnswer` for any output that is not the expected JSON.
- `related` and `brief` run `claude -p` with no tools and a fixed prompt, with the text sent on stdin and arguments as separate strings. No shell.

- [ ] **Step 1: Write failing tests** with a stub `claude` script on `PATH`: valid JSON returns the identifiers; invalid JSON and empty output return `NoAnswer`; `available()` is false when the binary is absent.
- [ ] **Step 2: Run to verify failure**: `cargo test --locked -p ofa linear_ai` — Expected: FAIL.
- [ ] **Step 3: Implement** with `std::process::Command`. The caller's worker enforces the timeout.
- [ ] **Step 4: Run to verify pass**: Expected: PASS.
- [ ] **Step 5: Commit**: `git commit -m "feat: find related Linear issues with Claude Code"`

---

### Task 7: Consent for sending issue text to the AI

**Files:**
- Modify: `crates/ofa/src/orchestrator/linear/ai.rs`
- Test: `crates/ofa/src/orchestrator/tests/linear_consent.rs`

**Interfaces:**
- Consumes: `related`, `brief` (Task 6).
- Produces: `pub(crate) struct Consent(bool)` held on the orchestrator service for the session, with `granted(&self) -> bool` and `grant(&mut self)`. AI calls take `&Consent` and return `Error::NeedsConsent` until granted. Not written to disk.

- [ ] **Step 1: Write failing test**: `related` with `Consent::default()` returns `NeedsConsent` and runs no process; after `grant` it runs the stub.
- [ ] **Step 2: Run to verify failure**: `cargo test --locked -p ofa linear_consent` — Expected: FAIL.
- [ ] **Step 3: Implement** the flag and the check at the top of each AI entry point.
- [ ] **Step 4: Run to verify pass**: Expected: PASS.
- [ ] **Step 5: Commit**: `git commit -m "feat: ask once per session before sending issue text to the AI"`

---

### Task 8: Linear key row in Settings

**Files:**
- Create: `crates/ofa/src/settings_window/pages/linear_key.rs`
- Modify: `crates/ofa/src/settings_window/pages.rs` (declare module; add the row)
- Modify: `crates/ofa/src/settings_window/catalog.rs` (one `entry(...)` for search)
- Modify: `crates/ofa/src/i18n/vi/settings.tsv` (one row per new English key)
- Test: `crates/ofa/src/settings_window/tests/linear_key.rs`

**Interfaces:**
- Consumes: `linear_key::save`, `linear_key::clear` (Task 2).
- Produces: a password-style text field and a Save button. The field clears after save. The status line shows "Saved" or the typed error, never the key. When `LINEAR_API_KEY` is set, the row says "Set by LINEAR_API_KEY".

- [ ] **Step 1: Write failing test**: saving an invalid key shows an error and stores nothing; the status text does not contain the key.
- [ ] **Step 2: Run to verify failure**: `cargo test --locked -p ofa linear_key` — Expected: FAIL.
- [ ] **Step 3: Implement** using the same control pattern as the existing text rows in `settings_window/controls`.
- [ ] **Step 4: Run to verify pass**: Expected: PASS.
- [ ] **Step 5: Commit**: `git commit -m "feat: enter the Linear key in Settings"`

---

### Task 9: Orchestrator view: search, status, create, related, start agent

**Files:**
- Create: `crates/ofa/src/orchestrator/view/linear_actions.rs`
- Modify: `crates/ofa/src/orchestrator/view/list.rs` (search field and buttons on Linear rows)
- Modify: `crates/ofa/src/orchestrator/view/detail.rs` (Linear buttons in the detail panel)
- Modify: `crates/ofa/src/orchestrator/view.rs` (declare module)
- Test: `crates/ofa/src/orchestrator/view/tests/linear_actions.rs` (create the `tests/` directory; the existing `view/tests.rs` is large, so new tests go in their own file)

**Interfaces:**
- Consumes: the worker (Task 4), `request` and `confirm` (Task 5), `ai::available`, `ai::related`, `Consent` (Tasks 6–7), and the existing `actions::Action::Dispatch`.
- Produces: buttons "Change status", "New issue", "Find related", "Start agent". Each write button opens a confirmation dialog showing `PendingWrite::summary`. Related results list with open and start-agent actions only. "Start agent" builds the same `DispatchRequest` the existing button builds, with the issue text as prompt.
- "Find related" is disabled with a tooltip when `ai::available()` is false.

- [ ] **Step 1: Write failing view test**: a Linear row shows the new buttons; a status change without confirmation enqueues no worker job; the disabled AI button enqueues no job.
- [ ] **Step 2: Run to verify failure**: `cargo test --locked -p ofa linear_actions` — Expected: FAIL.
- [ ] **Step 3: Implement** the buttons and dialog, reusing the existing dialog component.
- [ ] **Step 4: Run to verify pass**: Expected: PASS.
- [ ] **Step 5: Commit**: `git commit -m "feat: Linear search, status, create, and AI actions in the orchestrator"`

---

### Task 10: Verification

**Files:** none changed.

- [ ] **Step 1: Focused tests**: `cargo test --locked -p ofa linear` and `cargo test --locked -p ofa orchestrator` — Expected: PASS.
- [ ] **Step 2: Workspace tests**: `cargo test --locked --workspace` — Expected: PASS, or record each failure with its output.
- [ ] **Step 3: File size**: `bash scripts/check-file-size.sh` — Expected: no file over 1,000 lines.
- [ ] **Step 4: Native check**: needs a desktop and a Linear key. Report it as not run unless it was.
