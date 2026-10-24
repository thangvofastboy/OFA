use super::super::swap_panel::label;

#[test]
fn claude_swap_windows_read_as_short_labels() {
    assert_eq!(label("5 giờ"), "5H");
    assert_eq!(label("7 ngày"), "7D");
    // A model window keeps its name after the weekly label.
    assert_eq!(label("7 ngày Fable"), "7D Fable");
    assert_eq!(label("Something else"), "Something else");
}
