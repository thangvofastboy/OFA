// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/mcp/tests/tool_table.rs.
// Changes: every tool is checked against its `ofa` spelling.
use super::*;
use crate::mcp::tools::Effect;
use std::{collections::HashSet, ffi::OsString};

/// A tool with arguments, and the `ofa` command line that must build the
/// same command.
struct Spelling {
    tool: &'static str,
    arguments: &'static str,
    words: &'static [&'static str],
}

/// Every tool appears here, so none reaches what the CLI cannot.
const SPELLINGS: &[Spelling] = &[
    // keep-sorted start
    Spelling {
        tool: "browser_feedback",
        arguments: r#"{"wait_seconds":5}"#,
        words: &["feedback", "--wait", "5"],
    },
    Spelling {
        tool: "browser_list",
        arguments: "{}",
        words: &["browser", "list"],
    },
    Spelling {
        tool: "browser_open",
        arguments: r#"{"target":"https://a.test/","focus":false,"placement":"beside"}"#,
        words: &[
            "browser",
            "open",
            "https://a.test/",
            "--no-focus",
            "--beside",
        ],
    },
    Spelling {
        tool: "browser_reload",
        arguments: "{}",
        words: &["browser", "reload"],
    },
    Spelling {
        tool: "browser_text",
        arguments: r#"{"id":3}"#,
        words: &["browser", "text", "3"],
    },
    Spelling {
        tool: "checkpoint_create",
        arguments: r#"{"label":"before the refactor"}"#,
        words: &["checkpoint", "create", "before the refactor"],
    },
    Spelling {
        tool: "checkpoint_diff",
        arguments: r#"{"from":"1","to":"2"}"#,
        words: &["checkpoint", "diff", "1", "2"],
    },
    Spelling {
        tool: "checkpoint_list",
        arguments: "{}",
        words: &["checkpoint", "list"],
    },
    Spelling {
        tool: "checkpoint_restore",
        arguments: r#"{"id":"3"}"#,
        words: &["checkpoint", "restore", "3"],
    },
    Spelling {
        tool: "claude_activity",
        arguments: r#"{"pane":"w1:p2"}"#,
        words: &["claude", "activity", "--pane", "w1:p2"],
    },
    Spelling {
        tool: "claude_status",
        arguments: r#"{"pane":"w1:p2"}"#,
        words: &["claude", "status", "--pane", "w1:p2"],
    },
    Spelling {
        tool: "code_open",
        arguments: r#"{"path":"src/main.rs","line":12}"#,
        words: &["code", "open", "src/main.rs:12"],
    },
    Spelling {
        tool: "favorite_list",
        arguments: "{}",
        words: &["favorite", "status"],
    },
    Spelling {
        tool: "favorite_set",
        arguments: r#"{"favorite":true,"pane":"w1:p2"}"#,
        words: &["favorite", "on", "--pane", "w1:p2"],
    },
    Spelling {
        tool: "lessons_add",
        arguments: r#"{"text":"Run just ci","kind":"command"}"#,
        words: &["lessons", "add", "--kind", "command", "Run just ci"],
    },
    Spelling {
        tool: "lessons_list",
        arguments: "{}",
        words: &["lessons", "list"],
    },
    Spelling {
        tool: "lessons_search",
        arguments: r#"{"query":"build"}"#,
        words: &["lessons", "search", "build"],
    },
    Spelling {
        tool: "notes_get",
        arguments: "{}",
        words: &["notes", "get"],
    },
    Spelling {
        tool: "notes_list",
        arguments: "{}",
        words: &["notes", "list"],
    },
    Spelling {
        tool: "ports_list",
        arguments: "{}",
        words: &["ports", "list"],
    },
    Spelling {
        tool: "pr_checks",
        arguments: "{}",
        words: &["pr", "checks"],
    },
    Spelling {
        tool: "pr_comments",
        arguments: "{}",
        words: &["pr", "comments"],
    },
    Spelling {
        tool: "pr_log",
        arguments: r#"{"check":"build"}"#,
        words: &["pr", "log", "build"],
    },
    Spelling {
        tool: "pr_status",
        arguments: "{}",
        words: &["pr", "status"],
    },
    Spelling {
        tool: "security_list",
        arguments: r#"{"min_severity":"high"}"#,
        words: &["security", "list", "--min-severity", "high"],
    },
    Spelling {
        tool: "status",
        arguments: "{}",
        words: &["status"],
    },
    Spelling {
        tool: "tab_list",
        arguments: "{}",
        words: &["tab", "list"],
    },
    Spelling {
        tool: "task_list",
        arguments: r#"{"root":3}"#,
        words: &["task", "list", "--root", "3"],
    },
    Spelling {
        tool: "task_report",
        arguments: r#"{"text":"Design written","status":"failed","cancel_children":true}"#,
        words: &[
            "task",
            "report",
            "--status",
            "failed",
            "--cancel-children",
            "Design written",
        ],
    },
    Spelling {
        tool: "task_show",
        arguments: r#"{"id":3}"#,
        words: &["task", "show", "3"],
    },
    Spelling {
        tool: "task_spawn",
        arguments: r#"{"prompt":"Add CSV export","role":"code","model":"sonnet","profile":"alt","after":2}"#,
        words: &[
            "task",
            "spawn",
            "--role",
            "code",
            "--model",
            "sonnet",
            "--profile",
            "alt",
            "--after",
            "2",
            "Add CSV export",
        ],
    },
    Spelling {
        tool: "task_wait",
        arguments: r#"{"wait_seconds":30}"#,
        words: &["task", "wait", "--any", "--timeout", "30"],
    },
    Spelling {
        tool: "teleport",
        arguments: r#"{"host":"devbox","worktree":"feat-x"}"#,
        words: &["teleport", "--to", "devbox", "feat-x"],
    },
    Spelling {
        tool: "usage",
        arguments: "{}",
        words: &["usage"],
    },
    Spelling {
        tool: "window_list",
        arguments: "{}",
        words: &["window", "list"],
    },
    Spelling {
        tool: "worktree_note_set",
        arguments: r#"{"text":"Waiting on review"}"#,
        words: &["notes", "set", "Waiting on review"],
    },
    // keep-sorted end
];

/// The command `ofa` builds from `words`.
fn spelled(words: &[&str]) -> ControlCommand {
    let mut words = words.iter().map(OsString::from);
    let family = words.next().unwrap();
    crate::cli::control::parse(family, words)
        .unwrap_or_else(|error| panic!("{error}"))
        .command
}

/// Arguments filling every required property with a value its schema allows.
fn minimal(tool: &Tool) -> Value {
    let schema = &tool.input_schema;
    let mut arguments = Map::new();
    for name in schema["required"].as_array().unwrap() {
        let name = name.as_str().unwrap();
        let property = &schema["properties"][name];
        let value = if let Some(choices) = property["enum"].as_array() {
            choices[0].clone()
        } else if property["type"] == "integer" {
            Value::from(property["minimum"].as_u64().unwrap_or(0).max(1))
        } else if property["type"] == "boolean" {
            Value::from(true)
        } else if name == "from" || name == "id" {
            Value::from("1")
        } else {
            Value::from("x")
        };
        arguments.insert(name.into(), value);
    }
    Value::Object(arguments)
}

#[test]
fn every_tool_builds_the_command_its_cli_spelling_does() {
    for spec in tools::all() {
        assert!(
            SPELLINGS.iter().any(|spelling| spelling.tool == spec.name),
            "{} has no CLI spelling",
            spec.name
        );
    }
    for Spelling {
        tool,
        arguments,
        words,
    } in SPELLINGS
    {
        let arguments: Value = serde_json::from_str(arguments).unwrap();
        assert_eq!(
            build(tool, arguments).unwrap(),
            spelled(words),
            "{tool} as {words:?}"
        );
    }
}

#[test]
fn tool_names_are_unique_and_valid_mcp_names() {
    let mut seen = HashSet::new();
    for spec in tools::all() {
        assert!(seen.insert(spec.name), "{} twice", spec.name);
        assert!(
            !spec.name.is_empty()
                && spec.name.len() <= 64
                && spec
                    .name
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'_'),
            "{}",
            spec.name
        );
        assert!(tools::find(spec.name).is_some());
    }
    assert!(tools::find("no_such_tool").is_none());
}

#[test]
fn every_schema_is_a_closed_object_whose_required_arguments_exist() {
    for spec in tools::all() {
        let tool = spec.tool();
        let schema = &tool.input_schema;
        assert_eq!(schema["type"], "object", "{}", spec.name);
        assert_eq!(schema["additionalProperties"], false, "{}", spec.name);
        let properties = schema["properties"].as_object().unwrap();
        assert!(properties.contains_key("window"), "{}", spec.name);
        for required in spec.required {
            assert!(
                properties.contains_key(*required),
                "{}: {required}",
                spec.name
            );
        }
        assert!(!tool.description.is_empty() && tool.title.is_some());
    }
}

#[test]
fn every_tool_builds_from_its_required_arguments_alone() {
    for spec in tools::all() {
        let arguments = minimal(&spec.tool());
        assert!(
            build(spec.name, arguments.clone()).is_ok(),
            "{} with {arguments}",
            spec.name
        );
    }
}

#[test]
fn a_tool_missing_a_required_argument_is_refused() {
    for spec in tools::all() {
        for required in spec.required {
            let mut arguments = minimal(&spec.tool());
            arguments.as_object_mut().unwrap().remove(*required);
            assert!(
                build(spec.name, arguments).is_err(),
                "{} without {required}",
                spec.name
            );
        }
    }
}

#[test]
fn hints_follow_each_tools_effect() {
    for spec in tools::all() {
        let annotations = spec.tool().annotations.unwrap();
        assert_eq!(
            annotations.read_only_hint,
            spec.effect == Effect::Reads,
            "{}",
            spec.name
        );
        assert_eq!(
            annotations.destructive_hint,
            spec.effect == Effect::Removes,
            "{}",
            spec.name
        );
    }
    // What removes or moves work is marked so, though it only opens a dialog.
    for name in ["checkpoint_restore", "teleport"] {
        assert_eq!(tools::find(name).unwrap().effect, Effect::Removes, "{name}");
    }
}

#[test]
fn values_outside_a_tools_schema_are_refused() {
    assert!(matches!(
        build(
            "browser_open",
            json!({ "target": "x", "placement": "popup" })
        ),
        Err(Error::Choice {
            name: "placement",
            ..
        })
    ));
    assert!(matches!(
        build(
            "worktree_note_set",
            json!({ "text": "x".repeat(crate::cli::control::MAX_TEXT + 1) })
        ),
        Err(Error::TooLong { name: "text", .. })
    ));
    assert!(matches!(
        build("checkpoint_restore", json!({ "id": "../1" })),
        Err(Error::Type { name: "id", .. })
    ));
    assert!(matches!(
        build("code_open", json!({ "path": "a.rs", "line": 0 })),
        Err(Error::Range { name: "line", .. })
    ));
    assert!(matches!(
        build("favorite_set", json!({ "pane": "w1:p2" })),
        Err(Error::Missing { name: "favorite" })
    ));
    assert!(matches!(
        build("status", json!({ "shell": "rm -rf /" })),
        Err(Error::Unknown { .. })
    ));
}
