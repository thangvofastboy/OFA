//! An id without a host is acted on only when one endpoint holds it.
use crate::remote::{api::Failure, desk::single_match};

#[test]
fn one_match_is_used_and_none_is_none() {
    assert_eq!(single_match([2].into_iter()), Ok(Some(2)));
    assert_eq!(single_match(std::iter::empty()), Ok(None));
}

#[test]
fn an_id_on_two_hosts_is_refused_rather_than_guessed() {
    assert!(matches!(
        single_match([0, 1].into_iter()),
        Err(Failure::Refused(_))
    ));
}
