use super::*;

#[test]
fn the_eight_actions_are_distinct() {
    for (index, action) in RadialAction::ALL.iter().enumerate() {
        assert_eq!(
            RadialAction::ALL.iter().position(|other| other == action),
            Some(index)
        );
        assert!(!action.label().is_empty());
    }
}

#[test]
fn the_dead_zone_and_the_rim_pick_nothing() {
    let wheel = RadialWheel::new(500., 500.);
    assert_eq!(wheel.sector_at(500., 500.), None);
    assert_eq!(wheel.sector_at(510., 500.), None);
    assert_eq!(wheel.sector_at(800., 500.), None);
    assert_eq!(wheel.sector_at(f32::NAN, 500.), None);
}

#[test]
fn each_direction_picks_its_sector_clockwise_from_north() {
    let wheel = RadialWheel::new(500., 500.);
    // North, north-east, east, south-east, south, south-west, west, north-west.
    let points = [
        (500., 420.),
        (556., 444.),
        (580., 500.),
        (556., 556.),
        (500., 580.),
        (444., 556.),
        (420., 500.),
        (444., 444.),
    ];
    for (sector, (x, y)) in points.into_iter().enumerate() {
        assert_eq!(wheel.sector_at(x, y), Some(sector), "({x}, {y})");
        assert_eq!(wheel.action_at(x, y), Some(RadialAction::ALL[sector]));
    }
    assert_eq!(wheel.action_at(500., 420.), Some(RadialAction::SplitRight));
}
