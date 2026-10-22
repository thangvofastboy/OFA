use crate::orchestrator::diff_viewer::{DiffLine, DiffSnapshot, LineKind};

const SAMPLE_DIFF: &str = r#"diff --git a/src/main.rs b/src/main.rs
index 1234567..89abcdef 100644
--- a/src/main.rs
+++ b/src/main.rs
@@ -1,5 +1,6 @@
 fn main() {
-    println!("Hello, old world!");
+    println!("Hello, new world!");
+    println!("Welcome to OFA!");
 }
"#;

#[test]
fn parses_unified_diff_into_structured_hunks() {
    let diff = DiffSnapshot::parse(SAMPLE_DIFF);
    assert_eq!(diff.files.len(), 1);
    let file = &diff.files[0];
    assert_eq!(file.old_path, "src/main.rs");
    assert_eq!(file.new_path, "src/main.rs");
    assert_eq!(file.additions, 2);
    assert_eq!(file.deletions, 1);
    assert_eq!(diff.total_additions, 2);
    assert_eq!(diff.total_deletions, 1);

    assert_eq!(file.hunks.len(), 1);
    let hunk = &file.hunks[0];
    assert!(hunk.header.contains("@@ -1,5 +1,6 @@"));

    let additions: Vec<&DiffLine> = hunk
        .lines
        .iter()
        .filter(|l| l.kind == LineKind::Addition)
        .collect();
    assert_eq!(additions.len(), 2);
    assert_eq!(additions[0].text, "    println!(\"Hello, new world!\");");
    assert_eq!(additions[1].text, "    println!(\"Welcome to OFA!\");");

    let deletions: Vec<&DiffLine> = hunk
        .lines
        .iter()
        .filter(|l| l.kind == LineKind::Deletion)
        .collect();
    assert_eq!(deletions.len(), 1);
    assert_eq!(deletions[0].text, "    println!(\"Hello, old world!\");");
}

#[test]
fn handles_empty_and_multiple_files_diff() {
    let empty = DiffSnapshot::parse("");
    assert!(empty.files.is_empty());
    assert_eq!(empty.total_additions, 0);
    assert_eq!(empty.total_deletions, 0);

    let multi = r#"diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1 +1 @@
-old
+new
diff --git a/b.txt b/b.txt
--- a/b.txt
+++ b/b.txt
@@ -1 +1 @@
+another line
"#;
    let parsed = DiffSnapshot::parse(multi);
    assert_eq!(parsed.files.len(), 2);
    assert_eq!(parsed.files[0].old_path, "a.txt");
    assert_eq!(parsed.files[1].new_path, "b.txt");
    assert_eq!(parsed.total_additions, 2);
    assert_eq!(parsed.total_deletions, 1);
}
