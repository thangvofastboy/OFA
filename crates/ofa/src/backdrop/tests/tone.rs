use super::*;

fn pixels(colors: &[[u8; 3]]) -> DynamicImage {
    let mut picture = image::RgbImage::new(colors.len() as u32, 1);
    for (x, color) in colors.iter().enumerate() {
        picture.put_pixel(x as u32, 0, image::Rgb(*color));
    }
    DynamicImage::ImageRgb8(picture)
}

#[test]
fn a_solid_picture_tones_as_its_color() {
    assert_eq!(tone(&pixels(&[[200, 40, 40]; 4])), 0xc82828);
}

#[test]
fn the_vivid_part_of_a_picture_outweighs_its_grey() {
    // Mostly grey with one blue: a plain mean would be grey.
    let picture = pixels(&[[90, 90, 90], [90, 90, 90], [90, 90, 90], [20, 60, 220]]);
    assert_eq!(tone(&picture), 0x143cdc);
}

#[test]
fn a_grey_picture_tones_as_its_plain_mean() {
    assert_eq!(tone(&pixels(&[[0, 0, 0], [200, 200, 200]])), 0x646464);
}

#[test]
fn the_shown_picture_carries_its_tone() {
    let mut picture = Picture::default();
    let path = PathBuf::from("/pictures/a.png");
    assert_eq!(picture.tone(), None);
    picture.want(Some(path.clone()));
    picture.finish(path, Ok((pixel(), 0x123456)));
    assert_eq!(picture.tone(), Some(0x123456));
    picture.want(None);
    assert_eq!(picture.tone(), None);
}
