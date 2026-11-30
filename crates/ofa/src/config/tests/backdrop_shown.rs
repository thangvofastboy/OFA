use super::*;

#[test]
fn only_a_translucent_window_shows_its_picture() {
    let picture = env::temp_dir().join("sea.jpg");
    let mut backdrop = Backdrop {
        image: Some(picture.clone()),
        ..Backdrop::default()
    };
    assert_eq!(backdrop.shown_image(), None, "an opaque ground hides it");
    backdrop.opacity = 0.75;
    assert_eq!(backdrop.shown_image(), Some(picture));
    backdrop.image = None;
    assert_eq!(backdrop.shown_image(), None);
}
