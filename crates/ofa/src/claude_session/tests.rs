use super::locate::ConfigOrigin;
use super::*;
use serde_json::{Value, json};
use std::{fs, path::Path};

mod activity;
mod config_dir;
mod connectors;
mod context;
mod folder_jobs;
mod locate;
mod memory;
mod origin;
mod sub_agents;
mod window_size;

const SESSION: &str = "1b57a8cc-07d5-44f6-a964-35e5af9cd2da";

/// A fixture transcript, shaped after this machine's real ones with every
/// private value replaced.
fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/claude_session/tests/fixtures")
        .join(name);
    fs::read(path).unwrap()
}

fn lines(values: &[Value]) -> Vec<u8> {
    let mut out = Vec::new();
    for value in values {
        out.extend_from_slice(value.to_string().as_bytes());
        out.push(b'\n');
    }
    out
}

fn prompt(text: &str) -> Value {
    json!({ "type": "user", "message": { "role": "user", "content": text } })
}

/// A main-thread reply whose input totals `context` tokens.
fn reply(model: &str, context: u64) -> Value {
    json!({ "type": "assistant", "isSidechain": false,
        "message": { "model": model, "content": [{ "type": "text", "text": "ok" }],
            "usage": { "input_tokens": 1, "cache_creation_input_tokens": 0,
                "cache_read_input_tokens": context - 1, "output_tokens": 10 } } })
}

/// A temporary home with a `projects` folder holding one project.
struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("projects/-work-app")).unwrap();
        Self { dir }
    }
    fn path(&self) -> &Path {
        self.dir.path()
    }
    fn projects(&self) -> PathBuf {
        self.path().join("projects")
    }
    fn roots(&self) -> Vec<Root> {
        vec![Root {
            origin: ConfigOrigin::Default,
            path: self.projects(),
        }]
    }
    fn transcript(&self, bytes: &[u8]) -> PathBuf {
        let path = self.projects().join(format!("-work-app/{SESSION}.jsonl"));
        fs::write(&path, bytes).unwrap();
        path
    }
}

fn session() -> Session {
    Session::Id(SESSION.to_owned())
}
