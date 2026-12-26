use super::*;
use crate::control::client::help::usage;

#[test]
fn the_grid_says_where_it_opened() {
    let output = opened(
        "the agents grid",
        Response::Tab {
            reply: Reply::Opened {
                id: 9,
                workspace: "w_1".into(),
            },
        },
    )
    .unwrap();
    assert_eq!(
        output.text,
        "Opened the agents grid in tab 9 of workspace w_1"
    );
}

#[test]
fn grid_help_names_open_and_how_to_close() {
    let text = usage(Some("grid"));
    assert!(text.starts_with("ofa grid [open]\n"), "{text}");
    assert!(text.contains("ofa tab close ID"), "{text}");
    assert!(usage(None).contains("  grid "));
    assert!(usage(Some("tab")).contains("agents grid"));
}
