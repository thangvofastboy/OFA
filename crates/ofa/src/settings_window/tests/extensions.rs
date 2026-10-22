use crate::settings_window::pages::extensions::hit;

#[test]
fn search_matches_any_field_case_insensitively_and_empty_matches_all() {
    let (name, id) = (String::from("Annotate"), String::from("annotate"));
    let description = String::from("Comment on selections");
    assert!(hit("", &[&name]));
    assert!(hit("annot", &[&name, &id]));
    assert!(hit("selection", &[&name, &description]));
    assert!(!hit("jira", &[&name, &id, &description]));
}
