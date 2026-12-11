use super::PrBadge;
use crate::config::Theme;

#[test]
fn a_queued_pull_requests_badge_says_queued_and_its_place() {
    let theme = Theme::default();
    let mut pr = crate::pull_request::fixture().unwrap();
    assert_eq!(PrBadge::new(&pr, &theme).number, "#8");
    pr.queue = Some(crate::pull_request::QueueEntry { position: 2 });
    assert_eq!(PrBadge::new(&pr, &theme).number, "#8 queued 2");
    pr.queue = Some(crate::pull_request::QueueEntry { position: 0 });
    assert_eq!(PrBadge::new(&pr, &theme).number, "#8 queued");
}
