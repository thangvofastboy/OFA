//! The ledger's schema, one step per `PRAGMA user_version`. Steps only ever
//! append: a released step is never edited, since databases already ran it.
use super::{Error, Result};
use rusqlite::{Connection, TransactionBehavior};
use std::path::Path;

/// Each step brings the schema from its index to the next version.
pub(super) const STEPS: &[&str] = &[
    // 0 → 1: run metadata and timelines, and the tables later phases fill.
    r#"
CREATE TABLE run_meta (
    repo_uuid TEXT NOT NULL,
    run_id TEXT NOT NULL,
    branch TEXT,
    company TEXT,
    member_id TEXT,
    persona TEXT,
    routine TEXT,
    review_state TEXT NOT NULL DEFAULT 'running',
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (repo_uuid, run_id)
);
CREATE INDEX run_meta_branch_idx ON run_meta(repo_uuid, branch, updated_at);

CREATE TABLE timeline (
    id INTEGER PRIMARY KEY,
    repo_uuid TEXT NOT NULL,
    run_id TEXT NOT NULL,
    at INTEGER NOT NULL,
    kind TEXT NOT NULL,
    actor TEXT NOT NULL,
    payload_json TEXT NOT NULL
);
CREATE INDEX timeline_run_idx ON timeline(repo_uuid, run_id, id);
CREATE INDEX timeline_run_only_idx ON timeline(run_id, id);

CREATE TABLE cost_samples (
    id INTEGER PRIMARY KEY,
    repo_uuid TEXT NOT NULL,
    run_id TEXT NOT NULL,
    at INTEGER NOT NULL,
    model TEXT NOT NULL,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens INTEGER NOT NULL DEFAULT 0,
    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
    cost_micro_usd INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX cost_samples_run_idx ON cost_samples(repo_uuid, run_id, at);

CREATE TABLE scan_cursor (
    path TEXT PRIMARY KEY NOT NULL,
    offset INTEGER NOT NULL,
    modified_at INTEGER,
    updated_at INTEGER NOT NULL
);

CREATE TABLE routine_fires (
    id INTEGER PRIMARY KEY,
    company TEXT NOT NULL,
    routine TEXT NOT NULL,
    at INTEGER NOT NULL,
    run_id TEXT,
    outcome TEXT NOT NULL
);
CREATE INDEX routine_fires_idx ON routine_fires(company, routine, at);

CREATE TABLE autopilot_state (
    company TEXT PRIMARY KEY NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 0,
    paused_reason TEXT,
    updated_at INTEGER NOT NULL
);
"#,
    // 1 → 2: run worktrees for cost attribution, per-sample provenance and
    // de-duplication, and a scanner's per-file carry-over state.
    r#"
ALTER TABLE run_meta ADD COLUMN worktree TEXT;
CREATE INDEX run_meta_worktree_idx ON run_meta(worktree);

ALTER TABLE cost_samples ADD COLUMN source TEXT NOT NULL DEFAULT '';
ALTER TABLE cost_samples ADD COLUMN cwd TEXT;
ALTER TABLE cost_samples ADD COLUMN dedupe_key TEXT;
CREATE UNIQUE INDEX cost_samples_dedupe_idx ON cost_samples(dedupe_key);
CREATE INDEX cost_samples_at_idx ON cost_samples(at);
CREATE INDEX cost_samples_unattributed_idx ON cost_samples(run_id, cwd);

ALTER TABLE scan_cursor ADD COLUMN state_json TEXT;
"#,
    // 2 → 3: each company's autopilot mode by name, and the supervised
    // autopilot's approval queue.
    r#"
ALTER TABLE autopilot_state ADD COLUMN mode TEXT NOT NULL DEFAULT 'off';

CREATE TABLE autopilot_proposals (
    id INTEGER PRIMARY KEY,
    company TEXT NOT NULL,
    dedupe_key TEXT NOT NULL,
    status TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    decided_at INTEGER,
    proposal_json TEXT NOT NULL,
    outcome TEXT
);
CREATE INDEX autopilot_proposals_status_idx ON autopilot_proposals(company, status, id);
CREATE INDEX autopilot_proposals_key_idx ON autopilot_proposals(company, dedupe_key, id);
"#,
    // 3 → 4: the host a run's agent works on (an SSH destination; NULL is
    // this machine), and the host each cost sample's transcript was read on,
    // so remote worktree paths never attribute this machine's transcripts.
    r#"
ALTER TABLE run_meta ADD COLUMN host TEXT;
CREATE INDEX run_meta_host_idx ON run_meta(host, updated_at);

ALTER TABLE cost_samples ADD COLUMN host TEXT;
CREATE INDEX cost_samples_host_idx ON cost_samples(host, run_id, cwd);
"#,
    // 4 → 5: spend is summed per company and per member every half minute,
    // which would otherwise scan every run's metadata.
    r#"
CREATE INDEX run_meta_company_idx ON run_meta(company, member_id);
"#,
    // 5 → 6: samples past the retention horizon roll up into one row per
    // day and group, which counts the samples it stands for; cursors of
    // transcripts long gone are dropped.
    r#"
ALTER TABLE cost_samples ADD COLUMN samples INTEGER NOT NULL DEFAULT 1;
CREATE INDEX cost_samples_keyed_at_idx ON cost_samples(at) WHERE dedupe_key IS NOT NULL;
CREATE INDEX scan_cursor_updated_idx ON scan_cursor(updated_at);
"#,
    // 6 → 7: the agent dispatch hub's task trees and each root's limits.
    // AUTOINCREMENT so a pruned task's id, which timelines key, never recurs.
    // A pane is found by host, Herdr session and pane id, as a run's is;
    // its terminal id tells the task's agent from a later one in a reused pane.
    // A root's limits keep the company it was authorized under, whose push
    // guard every task of the tree gets.
    r#"
CREATE TABLE tasks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    root_id INTEGER NOT NULL,
    parent_id INTEGER,
    repo TEXT NOT NULL,
    title TEXT NOT NULL,
    prompt TEXT NOT NULL,
    role TEXT,
    kind TEXT NOT NULL,
    model TEXT,
    effort TEXT,
    state TEXT NOT NULL,
    after_id INTEGER,
    host TEXT,
    session TEXT,
    workspace TEXT,
    pane TEXT,
    terminal TEXT,
    agent_name TEXT,
    worktree TEXT,
    branch TEXT,
    report TEXT,
    report_status TEXT,
    reason TEXT,
    notice_delivered INTEGER NOT NULL DEFAULT 0,
    depth INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    updated_at INTEGER NOT NULL
);
CREATE INDEX tasks_root_idx ON tasks(root_id);
CREATE INDEX tasks_parent_idx ON tasks(parent_id);
CREATE INDEX tasks_state_idx ON tasks(state);
CREATE INDEX tasks_pane_idx ON tasks(pane, host, session);

CREATE TABLE task_limits (
    root_id INTEGER PRIMARY KEY NOT NULL,
    max_running INTEGER NOT NULL DEFAULT 3,
    max_total INTEGER NOT NULL DEFAULT 12,
    max_depth INTEGER NOT NULL DEFAULT 2,
    allowed_kinds TEXT NOT NULL DEFAULT '[]',
    budget_micro_usd INTEGER,
    company TEXT
);
"#,
    // 7 → 8: task actions. A paused tree starts no agents; a re-run names the
    // task it repeats; a launched task keeps the commit it started from, which
    // its diff and its cleanup's merge check are measured against.
    r#"
ALTER TABLE task_limits ADD COLUMN paused INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tasks ADD COLUMN retry_of INTEGER;
ALTER TABLE tasks ADD COLUMN base TEXT;
"#,
    // 8 → 9: Claude profiles. A root lists the claude-swap profiles its tree
    // may use without approval (empty: any enabled one); a task keeps the
    // profile it asked for (NULL: picked for it) and the one its agent runs
    // under (NULL: none, as for other AIs and other hosts).
    r#"
ALTER TABLE task_limits ADD COLUMN allowed_profiles TEXT NOT NULL DEFAULT '[]';
ALTER TABLE tasks ADD COLUMN profile TEXT;
ALTER TABLE tasks ADD COLUMN launch_profile TEXT;
"#,
    // 9 → 10: a run's entries by time, for its start, its latest activity
    // and its merges since a time; a run's metadata by run id alone; and
    // when each run started, which pruning its oldest entries no longer
    // moves. Starts are filled from the oldest entry left; NULL for none.
    r#"
CREATE INDEX IF NOT EXISTS timeline_run_at_idx ON timeline(repo_uuid, run_id, at);
CREATE INDEX IF NOT EXISTS run_meta_run_idx ON run_meta(run_id, updated_at);
ALTER TABLE run_meta ADD COLUMN started_at INTEGER;
UPDATE run_meta SET started_at = (SELECT MIN(t.at) FROM timeline t
    WHERE t.repo_uuid = run_meta.repo_uuid AND t.run_id = run_meta.run_id);
"#,
];

/// The newest schema this build reads and writes.
pub(crate) const SCHEMA_VERSION: i64 = STEPS.len() as i64;

pub(super) fn user_version(connection: &Connection) -> Result<i64> {
    Ok(connection.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

/// Runs every step past the database's version, each in its own
/// transaction with the version bump, so a failed step leaves the last
/// complete schema. A newer schema is refused rather than written to.
pub(super) fn migrate(connection: &mut Connection, path: &Path) -> Result<()> {
    let found = user_version(connection)?;
    if found > SCHEMA_VERSION {
        return Err(Error::NewerSchema {
            path: path.to_owned(),
            found,
            known: SCHEMA_VERSION,
        });
    }
    for (version, step) in (0_i64..)
        .zip(STEPS)
        .skip(usize::try_from(found).unwrap_or(0))
    {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = user_version(&transaction)?;
        if current > SCHEMA_VERSION {
            return Err(Error::NewerSchema {
                path: path.to_owned(),
                found: current,
                known: SCHEMA_VERSION,
            });
        }
        if current > version {
            continue;
        }
        transaction.execute_batch(step)?;
        transaction.pragma_update(None, "user_version", version + 1)?;
        transaction.commit()?;
    }
    Ok(())
}
