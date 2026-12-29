//! Worker-thread readers/writers for `remote::devloop`:
//! file system (Claude activity, notebook, lessons), Git checkpoints, and SQLite ledger.

use super::{Answer, Call, MAX_DIFF_BYTES, Op};
use crate::{
    checkpoint,
    claude_session::{
        activity,
        gather::{Pane, locate_pane},
        locate,
    },
    cost, gates,
    ledger::{self, Query},
    lessons::{self, Kind as LessonKind},
    notebook::{Kind as NoteKind, Library},
    remote::{api::Failure, pane_attach::pane_get},
};
use chrono::{Duration as ChronoDuration, Utc};
use serde_json::{Value, json};
use std::path::Path;

const MAX_NOTEBOOK_LIST: usize = 100;
const MAX_GATE_RUNS: usize = 20;

pub(super) fn execute(
    call: Call,
    ui_call: &dyn Fn(Op) -> Result<Answer, Failure>,
) -> Result<Value, Failure> {
    match call {
        Call::ClaudeActivity { pane } => claude_activity(pane, ui_call),
        Call::ClaudeSubAgents { panes } => super::sub_agents::read(panes, ui_call),
        Call::Cost { refresh } => Ok(cost_summary(refresh)),
        Call::ChangesScope { scope } => changes_scope(scope, ui_call),
        Call::CheckpointsList => checkpoints_list(ui_call),
        Call::CheckpointsCreate { label } => checkpoints_create(&label, ui_call),
        Call::CheckpointsDiff { from } => checkpoints_diff(&from, ui_call),
        Call::NotebookList => notebook_list(),
        Call::NotebookCreate { body, kind, title } => notebook_create(&kind, &title, &body),
        Call::NotebookToggle { field, id } => notebook_toggle(&id, &field),
        Call::NotebookDelete { id } => notebook_delete(&id),
        Call::LessonsList => lessons_list(ui_call),
        Call::LessonsAdd { kind, text } => lessons_add(&kind, &text, ui_call),
        Call::LessonsEdit { number, text } => lessons_edit(number, &text, ui_call),
        Call::LessonsForget { number } => lessons_forget(number, ui_call),
        Call::LessonsPin { number, pinned } => lessons_pin(number, pinned, ui_call),
        Call::Gates => gates_overview(ui_call),
        _ => Err(Failure::Unavailable),
    }
}

fn claude_activity(
    pane_override: Option<String>,
    ui_call: &dyn Fn(Op) -> Result<Answer, Failure>,
) -> Result<Value, Failure> {
    let Answer::Attachable(Some(focus)) = ui_call(Op::Attachable)? else {
        return Err(Failure::Refused(
            "Only a Claude session on this computer can be inspected".to_owned(),
        ));
    };
    let pane_id = pane_override.unwrap_or(focus.pane_id);
    let info = pane_get(&focus.socket, &pane_id)?;
    let cwd = info["cwd"].as_str();
    let home = crate::config::home().map_err(|_| Failure::Unavailable)?;
    let roots = locate::allowed_roots(cost::claude_roots(), &home);
    let Ok((located, _)) = locate_pane(
        &roots,
        Pane {
            cwd,
            info: Some(&info),
            launch: None,
        },
    ) else {
        return Ok(json!({
            "pane_id": pane_id,
            "plan": [],
            "sub_agents": [],
            "shells": [],
            "files": [],
        }));
    };
    let read = activity::read(&located).map_err(|err| Failure::Refused(err.to_string()))?;
    Ok(json!({
        "pane_id": pane_id,
        "plan": read.plan,
        "sub_agents": read.sub_agents,
        "shells": read.shells,
        "files": read.changed_files,
    }))
}

fn cost_summary(refresh: bool) -> Value {
    if refresh {
        cost::refresh();
    }
    match cost::spend() {
        Some(spend) => json!({
            "available": true,
            "today_usd": cost::usd(spend.today.cost_micro_usd),
            "month_usd": cost::usd(spend.month.cost_micro_usd),
            "today_tokens": cost::tokens(spend.today.tokens.total()),
            "month_tokens": cost::tokens(spend.month.tokens.total()),
            "today_micro": spend.today.cost_micro_usd,
            "month_micro": spend.month.cost_micro_usd,
        }),
        None => json!({
            "available": false,
            "today_usd": "$0.00",
            "month_usd": "$0.00",
            "today_tokens": "0",
            "month_tokens": "0",
            "today_micro": 0,
            "month_micro": 0,
        }),
    }
}

fn local_checkout(
    ui_call: &dyn Fn(Op) -> Result<Answer, Failure>,
) -> Result<checkpoint::Checkout, Failure> {
    let Answer::CheckoutInfo { checkout, .. } = ui_call(Op::CheckoutInfo)? else {
        return Err(Failure::Unavailable);
    };
    let Some(path) = checkout.and_then(|c| c.checkout) else {
        return Err(Failure::Refused(
            "Focus a local Git checkout first".to_owned(),
        ));
    };
    checkpoint::local::checkout(Path::new(&path)).map_err(|err| Failure::Refused(err.to_string()))
}

fn checkpoints_list(ui_call: &dyn Fn(Op) -> Result<Answer, Failure>) -> Result<Value, Failure> {
    let checkout = local_checkout(ui_call)?;
    let list = checkpoint::direct::list(&checkout, checkpoint::direct::here)
        .map_err(|err| Failure::Refused(err.to_string()))?;
    let items: Vec<Value> = list
        .into_iter()
        .map(|cp| {
            json!({
                "id": cp.id,
                "created": cp.created,
                "label": cp.label,
                "branch": cp.branch,
                "files": cp.diff.files,
                "additions": cp.diff.additions,
                "deletions": cp.diff.deletions,
            })
        })
        .collect();
    Ok(json!({
        "branch": checkout.branch,
        "checkpoints": items,
    }))
}

fn checkpoints_create(
    label: &str,
    ui_call: &dyn Fn(Op) -> Result<Answer, Failure>,
) -> Result<Value, Failure> {
    let checkout = local_checkout(ui_call)?;
    let clean_label: String = label
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    let label = if clean_label.trim().is_empty() {
        "Phone checkpoint"
    } else {
        clean_label.trim()
    };
    let created = checkpoint::direct::create(&checkout, label, checkpoint::direct::here)
        .map_err(|err| Failure::Refused(err.to_string()))?;
    Ok(json!({
        "created": created.is_some(),
        "id": created,
    }))
}

fn checkpoints_diff(
    from: &str,
    ui_call: &dyn Fn(Op) -> Result<Answer, Failure>,
) -> Result<Value, Failure> {
    let checkout = local_checkout(ui_call)?;
    let bytes = checkpoint::direct::diff(&checkout, from, None, checkpoint::direct::here_bytes)
        .map_err(|err| Failure::Refused(err.to_string()))?;
    let truncated = bytes.len() > MAX_DIFF_BYTES;
    let slice = &bytes[..bytes.len().min(MAX_DIFF_BYTES)];
    let diff = String::from_utf8_lossy(slice).into_owned();
    Ok(json!({
        "from": from,
        "diff": diff,
        "truncated": truncated,
    }))
}

fn note_json(note: &crate::notebook::Note) -> Value {
    json!({
        "id": note.id,
        "kind": note.kind.name(),
        "title": note.title,
        "body": note.body,
        "pinned": note.pinned,
        "done": note.done,
        "updated": note.updated.to_rfc3339(),
    })
}

fn notebook_list() -> Result<Value, Failure> {
    let lib = Library::open().map_err(|err| Failure::Refused(err.to_string()))?;
    let notes = lib
        .list()
        .map_err(|err| Failure::Refused(err.to_string()))?;
    let items: Vec<Value> = notes
        .iter()
        .take(MAX_NOTEBOOK_LIST)
        .map(note_json)
        .collect();
    Ok(json!({ "notes": items }))
}

fn notebook_create(kind: &str, title: &str, body: &str) -> Result<Value, Failure> {
    let lib = Library::open().map_err(|err| Failure::Refused(err.to_string()))?;
    let kind = NoteKind::parse(kind).unwrap_or(NoteKind::Note);
    let note = lib
        .create(kind, title, body)
        .map_err(|err| Failure::Refused(err.to_string()))?;
    Ok(note_json(&note))
}

fn notebook_toggle(id: &str, field: &str) -> Result<Value, Failure> {
    let lib = Library::open().map_err(|err| Failure::Refused(err.to_string()))?;
    let note = lib
        .edit(id, |note| {
            if field == "pinned" {
                note.pinned = !note.pinned;
            } else {
                note.done = !note.done;
            }
        })
        .map_err(|err| Failure::Refused(err.to_string()))?;
    Ok(note_json(&note))
}

fn notebook_delete(id: &str) -> Result<Value, Failure> {
    let lib = Library::open().map_err(|err| Failure::Refused(err.to_string()))?;
    lib.delete(id)
        .map_err(|err| Failure::Refused(err.to_string()))?;
    Ok(json!({ "deleted": true, "id": id }))
}

fn focused_repo_id(ui_call: &dyn Fn(Op) -> Result<Answer, Failure>) -> Result<uuid::Uuid, Failure> {
    let Answer::CheckoutInfo { repo_id, .. } = ui_call(Op::CheckoutInfo)? else {
        return Err(Failure::Unavailable);
    };
    repo_id.ok_or_else(|| Failure::Refused("Focus a Git repository first".to_owned()))
}

fn lessons_json(repo: uuid::Uuid, list: &lessons::Lessons) -> Value {
    let items: Vec<Value> = list
        .items()
        .iter()
        .enumerate()
        .map(|(index, lesson)| {
            json!({
                "number": index + 1,
                "kind": format!("{:?}", lesson.kind).to_ascii_lowercase(),
                "confidence": lesson.confidence,
                "pinned": lesson.pinned,
                "seen": lesson.seen,
                "text": lesson.text,
            })
        })
        .collect();
    json!({
        "repo_id": repo.hyphenated().to_string(),
        "lessons": items,
    })
}

fn lessons_list(ui_call: &dyn Fn(Op) -> Result<Answer, Failure>) -> Result<Value, Failure> {
    let Answer::CheckoutInfo { repo_id, .. } = ui_call(Op::CheckoutInfo)? else {
        return Err(Failure::Unavailable);
    };
    let Some(repo) = repo_id else {
        return Ok(json!({ "repo_id": null, "lessons": [] }));
    };
    let found = lessons::load(repo);
    Ok(lessons_json(repo, &found))
}

fn parse_lesson_kind(kind: &str) -> LessonKind {
    match kind.trim().to_ascii_lowercase().as_str() {
        "gotcha" | "pitfall" | "warning" | "bug" => LessonKind::Gotcha,
        "command" => LessonKind::Command,
        "decision" => LessonKind::Decision,
        "preference" | "convention" | "style" => LessonKind::Preference,
        "handoff" => LessonKind::Handoff,
        _ => LessonKind::Fact,
    }
}

fn lessons_add(
    kind: &str,
    text: &str,
    ui_call: &dyn Fn(Op) -> Result<Answer, Failure>,
) -> Result<Value, Failure> {
    let repo = focused_repo_id(ui_call)?;
    let parsed_kind = parse_lesson_kind(kind);
    let updated = lessons::modify(repo, |found| {
        found.add(text, parsed_kind)?;
        Ok(())
    })
    .map_err(|err| Failure::Refused(err.to_string()))?;
    Ok(lessons_json(repo, &updated))
}

fn changes_scope(
    scope: crate::review::Scope,
    ui_call: &dyn Fn(Op) -> Result<Answer, Failure>,
) -> Result<Value, Failure> {
    let Answer::CheckoutInfo { checkout, .. } = ui_call(Op::CheckoutInfo)? else {
        return Err(Failure::Unavailable);
    };
    let Some(input) = checkout else {
        return Err(Failure::Refused(
            "No local Git checkout is focused.".to_owned(),
        ));
    };
    let changes = crate::review::changes_in(&input, scope)
        .map_err(|err| Failure::Refused(err.to_string()))?;
    serde_json::to_value(changes).map_err(|_| Failure::Unavailable)
}

fn lessons_edit(
    number: usize,
    text: &str,
    ui_call: &dyn Fn(Op) -> Result<Answer, Failure>,
) -> Result<Value, Failure> {
    let repo = focused_repo_id(ui_call)?;
    let updated = lessons::modify(repo, |found| {
        found.edit(number, text)?;
        Ok(())
    })
    .map_err(|err| Failure::Refused(err.to_string()))?;
    Ok(lessons_json(repo, &updated))
}

fn lessons_forget(
    number: usize,
    ui_call: &dyn Fn(Op) -> Result<Answer, Failure>,
) -> Result<Value, Failure> {
    let repo = focused_repo_id(ui_call)?;
    let updated = lessons::modify(repo, |found| {
        found.forget(number)?;
        Ok(())
    })
    .map_err(|err| Failure::Refused(err.to_string()))?;
    Ok(lessons_json(repo, &updated))
}

fn lessons_pin(
    number: usize,
    pinned: bool,
    ui_call: &dyn Fn(Op) -> Result<Answer, Failure>,
) -> Result<Value, Failure> {
    let repo = focused_repo_id(ui_call)?;
    let updated = lessons::modify(repo, |found| Ok(found.set_pinned(number, pinned)?))
        .map_err(|err| Failure::Refused(err.to_string()))?;
    Ok(lessons_json(repo, &updated))
}

fn gates_overview(ui_call: &dyn Fn(Op) -> Result<Answer, Failure>) -> Result<Value, Failure> {
    let Answer::CheckoutInfo { company, .. } = ui_call(Op::CheckoutInfo)? else {
        return Err(Failure::Unavailable);
    };
    let Some(handle) = ledger::global() else {
        return Ok(json!({ "runs": [] }));
    };
    let ledger_path = handle.path();
    let since = Utc::now() - ChronoDuration::days(14);
    let Ok(open_runs) = ledger::read_company_open_runs(ledger_path, &company, since) else {
        return Ok(json!({ "runs": [] }));
    };
    let runs: Vec<Value> = open_runs
        .into_iter()
        .take(MAX_GATE_RUNS)
        .filter_map(|run| {
            let repo = run.stored.repo;
            let entries = ledger::read_timeline(
                ledger_path,
                &Query {
                    repo: Some(repo),
                    run: run.run.clone(),
                    after: None,
                    limit: 100,
                },
            )
            .ok()?;
            let e2e = gates::from_entries(&entries, gates::GateKind::E2e);
            let review = gates::from_entries(&entries, gates::GateKind::Review);
            Some(json!({
                "run_id": run.run,
                "branch": run.stored.meta.branch,
                "persona": run.stored.meta.persona,
                "e2e": e2e.key(),
                "e2e_label": e2e.label(),
                "code_review": review.key(),
                "code_review_label": review.label(),
            }))
        })
        .collect();
    Ok(json!({ "runs": runs }))
}
