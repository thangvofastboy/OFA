#![allow(dead_code)]

//! Terminal error auto-diagnosis and natural language query resolver.

use serde::{Deserialize, Serialize};

/// Recognized categories of terminal failures.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorKind {
    RustCompiler { code: String, message: String },
    NodeStackTrace { error_name: String, message: String },
    PythonTraceback { exception: String, message: String },
    GitConflict { files: Vec<String> },
    GenericFailure { exit_code: i32 },
}

/// Structured diagnosis result with human-readable summary and prompt suggestion.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosisResult {
    pub kind: ErrorKind,
    pub summary: String,
    pub suggested_prompt: String,
}

/// Diagnoses terminal output given recent lines and process exit code.
pub fn diagnose_terminal_output(output: &str, exit_code: Option<i32>) -> Option<DiagnosisResult> {
    if exit_code == Some(0) {
        return None;
    }

    // 1. Rust Compiler errors: error[E0308]: mismatched types
    if let Some(pos) = output.find("error[E") {
        let snippet = &output[pos..];
        if let Some(bracket_end) = snippet.find(']') {
            let code = snippet[6..bracket_end].to_string();
            let rest = &snippet[bracket_end + 1..];
            let message = rest
                .lines()
                .next()
                .map(|l| l.trim_start_matches(':').trim())
                .unwrap_or("compiler error")
                .to_string();

            return Some(DiagnosisResult {
                kind: ErrorKind::RustCompiler {
                    code: code.clone(),
                    message: message.clone(),
                },
                summary: format!("Rust [E{}]: {}", code, message),
                suggested_prompt: format!(
                    "Fix Rust compiler error E{}: {}. Analyze the code and provide a diff.",
                    code, message
                ),
            });
        }
    }

    // 2. Git Merge Conflicts: CONFLICT (content): Merge conflict in ...
    if output.contains("CONFLICT") || output.contains("Merge conflict in") {
        let mut conflicted = Vec::new();
        for line in output.lines() {
            if let Some(idx) = line.find("Merge conflict in ") {
                let file = line[idx + 18..].trim();
                conflicted.push(file.to_string());
            }
        }
        if !conflicted.is_empty() {
            return Some(DiagnosisResult {
                kind: ErrorKind::GitConflict {
                    files: conflicted.clone(),
                },
                summary: format!("Git conflict in {} file(s)", conflicted.len()),
                suggested_prompt: format!(
                    "Resolve git merge conflicts in: {}. Retain desired logic and clean conflict markers.",
                    conflicted.join(", ")
                ),
            });
        }
    }

    // 3. Node.js stack traces: TypeError: ... / ReferenceError: ...
    for err_prefix in &["TypeError:", "ReferenceError:", "SyntaxError:", "Error:"] {
        if let Some(pos) = output.find(err_prefix) {
            let line = output[pos..].lines().next().unwrap_or("").trim();
            let parts: Vec<&str> = line.splitn(2, ':').collect();
            let err_name = parts[0].trim().to_string();
            let msg = if parts.len() > 1 {
                parts[1].trim().to_string()
            } else {
                "runtime error".to_string()
            };

            return Some(DiagnosisResult {
                kind: ErrorKind::NodeStackTrace {
                    error_name: err_name.clone(),
                    message: msg.clone(),
                },
                summary: format!("{}: {}", err_name, msg),
                suggested_prompt: format!(
                    "Debug Node.js {}: {}. Inspect the stack trace and fix the root cause.",
                    err_name, msg
                ),
            });
        }
    }

    // 4. Python Traceback
    if output.contains("Traceback (most recent call last):") {
        let last_line = output.lines().rev().find(|l| !l.trim().is_empty());
        if let Some(line) = last_line {
            let parts: Vec<&str> = line.splitn(2, ':').collect();
            let exc = parts[0].trim().to_string();
            let msg = if parts.len() > 1 {
                parts[1].trim().to_string()
            } else {
                "python error".to_string()
            };

            return Some(DiagnosisResult {
                kind: ErrorKind::PythonTraceback {
                    exception: exc.clone(),
                    message: msg.clone(),
                },
                summary: format!("{}: {}", exc, msg),
                suggested_prompt: format!(
                    "Fix Python exception {}: {}. Check the traceback and resolve the issue.",
                    exc, msg
                ),
            });
        }
    }

    // 5. Generic Non-Zero Exit Code
    if let Some(code) = exit_code
        && code != 0
    {
        return Some(DiagnosisResult {
            kind: ErrorKind::GenericFailure { exit_code: code },
            summary: format!("Command failed with exit code {}", code),
            suggested_prompt: format!(
                "The previous command exited with code {}. Analyze recent terminal output and fix the failure.",
                code
            ),
        });
    }

    None
}

/// Resolves natural language input queries prefixed with `??` or `how to:`.
pub fn resolve_natural_language_query(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim();
    let query = if let Some(q) = trimmed.strip_prefix("??") {
        q.trim()
    } else if let Some(q) = trimmed.strip_prefix("how to:") {
        q.trim()
    } else {
        return None;
    };

    if query.is_empty() {
        return None;
    }

    let q_lower = query.to_lowercase();

    // Built-in common command pattern translations
    if q_lower.contains("revert commit") || q_lower.contains("undo commit") {
        return Some((
            "git reset --soft HEAD~1".to_string(),
            "Undo the last commit while keeping modified changes staged".to_string(),
        ));
    }
    if q_lower.contains("list open ports") || q_lower.contains("listening ports") {
        return Some((
            "lsof -i -P -n | grep LISTEN".to_string(),
            "List all TCP ports currently in listening state".to_string(),
        ));
    }
    if q_lower.contains("find large files") || q_lower.contains("disk usage") {
        return Some((
            "du -ah . | sort -rh | head -n 10".to_string(),
            "Display the 10 largest files in the current directory".to_string(),
        ));
    }
    if q_lower.contains("kill process on port") {
        return Some((
            "npx kill-port <port>".to_string(),
            "Terminate process listening on a specified port".to_string(),
        ));
    }

    // Fallback: prompt for AI resolution
    Some((
        format!("ofa assist '{}'", query),
        format!(
            "Query AI assistant to generate shell command for: {}",
            query
        ),
    ))
}
