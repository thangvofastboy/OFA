//! Claude's answer is read lossily, and a run whose output something it
//! started still holds ends instead of blocking the worker.
#![cfg(unix)]
#![allow(clippy::expect_used)]

use crate::orchestrator::linear::{self, AiError};
use std::time::{Duration, Instant};

fn script(dir: &std::path::Path, body: &str) -> String {
    let path = dir.join("claude");
    crate::test_executable::write(&path, format!("#!/bin/sh\ncat >/dev/null\n{body}\n"), 0o755)
        .expect("write script");
    path.to_str().expect("utf-8 path").to_owned()
}

#[test]
fn a_stray_byte_does_not_empty_the_answer() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let program = script(dir.path(), r#"printf '["ENG-1"]\377'"#);
    let text = linear::run(&program, "prompt").expect("an answer");
    assert_eq!(text, "[\"ENG-1\"]\u{FFFD}");
}

#[test]
fn a_background_child_holding_the_output_does_not_hang_the_worker() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let program = script(dir.path(), "sleep 30 &\nprintf '[]'");
    let start = Instant::now();
    let error = linear::run(&program, "prompt").expect_err("output held");
    assert!(matches!(error, AiError::NoAnswer), "{error:?}");
    assert!(start.elapsed() < Duration::from_secs(15));
}
