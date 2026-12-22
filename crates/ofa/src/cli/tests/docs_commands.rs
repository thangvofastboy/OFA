use super::*;
use control::{ControlCommand, DocsCommand};

fn parse(args: &[&str]) -> Result<control::Invocation, CliError> {
    LaunchOptions::parse(args.iter().copied()).map(|options| match options.mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    })
}

#[test]
fn docs_outlines_all_files_or_some_and_prints_a_section() {
    assert_eq!(
        parse(&["docs"]).unwrap().command,
        ControlCommand::Docs(DocsCommand::Outline {
            files: vec![],
            repo: None
        })
    );
    assert_eq!(
        parse(&["docs", "outline", "a.md", "b.md"]).unwrap().command,
        ControlCommand::Docs(DocsCommand::Outline {
            files: vec!["a.md".into(), "b.md".into()],
            repo: None
        })
    );
    assert_eq!(
        parse(&["docs", "section", "a.md", "Exit", "codes"])
            .unwrap()
            .command,
        ControlCommand::Docs(DocsCommand::Section {
            file: "a.md".into(),
            title: "Exit codes".into(),
            repo: None
        })
    );
}

#[test]
fn docs_section_needs_a_file_and_a_title() {
    assert!(parse(&["docs", "section"]).is_err());
    assert!(parse(&["docs", "section", "a.md"]).is_err());
    assert!(parse(&["docs", "grep"]).is_err());
}
