use crate::assist::diagnose::*;
use core::prelude::v1::test;

#[test]
fn diagnoses_rust_compiler_errors() {
    let output = "error[E0308]: mismatched types\n  --> src/main.rs:10:5\n   |\n10 |     let x: u32 = \"str\";";
    let res = diagnose_terminal_output(output, Some(101));
    assert!(res.is_some());
    let diag = res.unwrap();
    match diag.kind {
        ErrorKind::RustCompiler { code, message } => {
            assert_eq!(code, "E0308");
            assert!(message.contains("mismatched types"));
        }
        _ => panic!("Expected RustCompiler error kind"),
    }
    assert!(diag.suggested_prompt.contains("E0308"));
}

#[test]
fn diagnoses_git_conflicts() {
    let output = "Auto-merging src/app.rs\nCONFLICT (content): Merge conflict in src/app.rs\nAutomatic merge failed";
    let res = diagnose_terminal_output(output, Some(1));
    assert!(res.is_some());
    let diag = res.unwrap();
    match diag.kind {
        ErrorKind::GitConflict { files } => {
            assert_eq!(files, vec!["src/app.rs"]);
        }
        _ => panic!("Expected GitConflict error kind"),
    }
}

#[test]
fn diagnoses_node_and_python_errors() {
    let node_out =
        "TypeError: Cannot read properties of undefined (reading 'foo')\n    at bar.js:10";
    let res = diagnose_terminal_output(node_out, Some(1));
    assert!(res.is_some());
    let diag = res.unwrap();
    match diag.kind {
        ErrorKind::NodeStackTrace { error_name, .. } => {
            assert_eq!(error_name, "TypeError");
        }
        _ => panic!("Expected NodeStackTrace"),
    }

    let py_out = "Traceback (most recent call last):\n  File \"app.py\", line 1\nZeroDivisionError: division by zero";
    let res_py = diagnose_terminal_output(py_out, Some(1));
    assert!(res_py.is_some());
}

#[test]
fn natural_language_query_resolves_git_and_ports() {
    let res = resolve_natural_language_query("?? revert commit keep changes");
    assert!(res.is_some());
    let (cmd, desc) = res.unwrap();
    assert_eq!(cmd, "git reset --soft HEAD~1");
    assert!(desc.contains("Undo the last commit"));

    let res_port = resolve_natural_language_query("how to: list open ports");
    assert!(res_port.is_some());
    let (cmd, _) = res_port.unwrap();
    assert!(cmd.contains("LISTEN"));
}
