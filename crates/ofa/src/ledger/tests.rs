use super::*;

mod autopilot;
mod cost;
mod cost_retention;
mod gate_failure;
mod handle;
mod hosts;
mod members;
mod metadata_lookup;
mod migrate;
mod purge;
mod query_cost;
mod review;
mod routine_fires;
mod store;
mod tasks;
mod tree_spend;

fn repo() -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, b"/work/app/.git")
}

fn entry(kind: TimelineKind) -> NewEntry {
    NewEntry::now(kind, actor::USER, serde_json::json!({}))
}

fn run(name: &str) -> Subject {
    Subject::Run {
        repo: repo(),
        run: name.into(),
    }
}

fn query(name: &str) -> Query {
    Query {
        repo: Some(repo()),
        run: name.into(),
        after: None,
        limit: MAX_ROWS,
    }
}

fn kinds(entries: &[Entry]) -> Vec<TimelineKind> {
    entries.iter().map(|entry| entry.kind).collect()
}
