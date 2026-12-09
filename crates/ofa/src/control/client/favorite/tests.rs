use super::status_text;

#[test]
fn status_names_each_starred_pane() {
    assert_eq!(status_text(&[]), "No favorite agents on the window's host");
    assert_eq!(
        status_text(&["p1".into(), "w2:p3".into()]),
        "Favorite agents: p1, w2:p3"
    );
}
