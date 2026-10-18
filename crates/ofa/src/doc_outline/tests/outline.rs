use super::*;

const DOC: &str = "# Title\nintro\n\n## One\nalpha\n```sh\n# not a heading\n```\n### Deep\nbeta\n\n## Two\ngamma\n";

#[test]
fn headings_have_levels_lines_and_sizes_and_skip_code_fences() {
    let found = headings(DOC);
    let titles: Vec<_> = found
        .iter()
        .map(|h| (h.level, h.line, h.title.as_str()))
        .collect();
    assert_eq!(
        titles,
        [
            (1, 1, "Title"),
            (2, 4, "One"),
            (3, 9, "Deep"),
            (2, 12, "Two")
        ]
    );
    assert!(found.iter().all(|heading| heading.tokens > 0));
    assert!(heading("#nospace").is_none());
    assert!(heading("####### seven").is_none());
}

#[test]
fn a_section_runs_to_the_next_heading_of_its_level() {
    let one = section(DOC, "one").unwrap();
    assert!(one.starts_with("## One") && one.contains("### Deep") && one.contains("beta"));
    assert!(!one.contains("gamma"));
    assert_eq!(section(DOC, "Two").unwrap(), "## Two\ngamma");
    assert_eq!(section(DOC, "Deep").unwrap(), "### Deep\nbeta");
    assert!(section(DOC, "Missing").is_none());
}

#[test]
fn a_long_section_is_cut_at_a_character_boundary() {
    let text = format!("# Big\n{}", "é".repeat(MAX_SECTION));
    let cut = section(&text, "Big").unwrap();
    assert!(cut.len() <= MAX_SECTION);
}

#[test]
fn files_skip_hidden_build_and_linked_folders() {
    let root = tempfile::tempdir().unwrap();
    for path in [
        "README.md",
        "docs/a.md",
        ".git/x.md",
        "target/y.md",
        "docs/b.txt",
    ] {
        let full = root.path().join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, "# t\n").unwrap();
    }
    assert_eq!(
        files(root.path()),
        [PathBuf::from("README.md"), PathBuf::from("docs/a.md")]
    );
}

#[test]
fn reading_stays_inside_the_repository_and_on_markdown() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.md"), "# A\n").unwrap();
    fs::write(root.path().join("secret.txt"), "x").unwrap();
    assert_eq!(read(root.path(), Path::new("a.md")).unwrap(), "# A\n");
    for bad in ["../a.md", "/etc/passwd", "secret.txt", "./a.md"] {
        assert!(
            matches!(
                read(root.path(), Path::new(bad)),
                Err(Error::NotMarkdown(_))
            ),
            "{bad}"
        );
    }
    assert!(matches!(
        read(root.path(), Path::new("gone.md")),
        Err(Error::NotMarkdown(_) | Error::Read { .. })
    ));
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_repository_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("x.md"), "# X\n").unwrap();
    std::os::unix::fs::symlink(outside.path().join("x.md"), root.path().join("x.md")).unwrap();
    assert!(matches!(
        read(root.path(), Path::new("x.md")),
        Err(Error::NotMarkdown(_))
    ));
}
