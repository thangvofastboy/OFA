#![allow(clippy::unwrap_used)]
use super::*;

fn query(text: &str) -> Query {
    Query {
        text: text.into(),
        ..Query::default()
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("src/Controller.php"),
        "<?php\nclass HomeController {\n    public function index() { return $this->render('home'); }\n}\n",
    )
    .unwrap();
    std::fs::write(root.join("README.md"), "# Home\nrender pages\n").unwrap();
    std::fs::write(root.join("logo.png"), b"\x89PNG\0\0render").unwrap();
    dir
}

#[test]
fn every_matching_line_is_found_in_file_and_line_order() {
    let dir = project();
    let files = ["README.md", "logo.png", "src/Controller.php", "missing.txt"];
    let regex = query("RENDER").compile().unwrap();
    let found = search(dir.path(), &files, &regex, None, &AtomicBool::new(false));
    let lines: Vec<(usize, u32)> = found.hits.iter().map(|hit| (hit.file, hit.line)).collect();
    assert_eq!(
        lines,
        [(0, 2), (2, 3)],
        "the binary and the missing file are skipped"
    );
    assert_eq!(found.searched, 2);
    let hit = &found.hits[1];
    assert!(
        hit.preview.starts_with("public function"),
        "indentation trimmed: {}",
        hit.preview
    );
    assert_eq!(&hit.preview[hit.found.clone()], "render");
    assert!(!found.truncated);
}

#[test]
fn case_whole_words_and_regexes_narrow_the_search() {
    let dir = project();
    let files = ["src/Controller.php", "README.md"];
    let count = |query: Query| {
        let regex = query.compile().unwrap();
        search(dir.path(), &files, &regex, None, &AtomicBool::new(false))
            .hits
            .len()
    };
    assert_eq!(count(query("home")), 3);
    assert_eq!(
        count(Query {
            case_sensitive: true,
            ..query("home")
        }),
        1
    );
    assert_eq!(
        count(Query {
            whole_word: true,
            ..query("Home")
        }),
        2,
        "not HomeController"
    );
    assert_eq!(
        count(Query {
            regex: true,
            ..query(r"function \w+\(")
        }),
        1
    );
    assert_eq!(count(query("(")), 1, "plain text is literal");
    assert!(
        Query {
            regex: true,
            ..query("(")
        }
        .compile()
        .is_err()
    );
}

#[test]
fn a_cancelled_search_stops_and_results_are_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let text: String = (0..MAX_FILE_HITS + 50)
        .map(|i| format!("needle {i}\n"))
        .collect();
    let names: Vec<String> = (0..20).map(|i| format!("f{i}.txt")).collect();
    for name in &names {
        std::fs::write(dir.path().join(name), &text).unwrap();
    }
    let files: Vec<&str> = names.iter().map(String::as_str).collect();
    let regex = query("needle").compile().unwrap();
    let found = search(dir.path(), &files, &regex, None, &AtomicBool::new(false));
    assert_eq!(found.hits.len(), MAX_HITS);
    assert!(found.truncated);
    assert!(found.hits.iter().filter(|hit| hit.file == 0).count() <= MAX_FILE_HITS);
    let stopped = search(dir.path(), &files, &regex, None, &AtomicBool::new(true));
    assert!(stopped.hits.is_empty());
}

#[test]
fn a_long_line_is_cut_around_its_match() {
    let line = format!("{}needle{}", "a".repeat(5000), "b".repeat(5000));
    let (text, found) = preview(line.as_bytes(), 5000..5006);
    assert_eq!(&text[found.clone()], "needle");
    assert!(text.starts_with('\u{2026}'));
    assert!(text.chars().count() < 2 * PREVIEW_CHARS + 10);
}

mod index;
mod replace;
