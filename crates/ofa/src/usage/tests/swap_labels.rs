use super::super::swap_panel::label;

#[test]
fn claude_swap_windows_read_in_the_apps_words() {
    assert_eq!(label("5 giờ"), "Session");
    assert_eq!(label("7 ngày"), "Weekly");
    // A model window keeps its name after the weekly word.
    assert_eq!(label("7 ngày Fable"), "Weekly Fable");
    assert_eq!(label("Something else"), "Something else");
}
