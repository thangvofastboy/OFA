use super::*;

#[test]
fn scans_and_categorizes_markers() {
    let mut radar = MinimapRadar::new(1000, 500.0);

    radar.scan_and_add_line(50, "Downloading packages... ok");
    radar.scan_and_add_line(120, "error[E0425]: cannot find value");
    radar.scan_and_add_line(300, "warning: unused import");
    radar.scan_and_add_line(800, "test result: ok. 45 passed");

    let errors = radar.markers_by_tag(MinimapTag::Error);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].line, 120);

    let warnings = radar.markers_by_tag(MinimapTag::Warning);
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].line, 300);

    let successes = radar.markers_by_tag(MinimapTag::Success);
    assert_eq!(successes.len(), 2);
}

#[test]
fn pixel_line_conversions() {
    let radar = MinimapRadar::new(1000, 500.0);

    // Line 500 is exactly middle of 1000 lines -> 250px on 500px strip
    let y = radar.line_to_pixel_y(500);
    assert_eq!(y, 250.0);

    // Click at 250px translates to line 500
    let line = radar.pixel_y_to_line(250.0);
    assert_eq!(line, 500);

    // Click beyond top or bottom clamps safely
    assert_eq!(radar.pixel_y_to_line(-50.0), 0);
    assert_eq!(radar.pixel_y_to_line(1000.0), 1000);
}
