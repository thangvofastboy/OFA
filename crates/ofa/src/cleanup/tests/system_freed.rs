//! Which way what a system command freed may be off.
use super::*;
use crate::cleanup::remove::{apt_freed, package_freed};

#[test]
fn apt_clean_measured_again_is_exact() {
    let freed = apt_freed(CacheSize::Exact(100), Some(CacheSize::Exact(10)));
    assert_eq!(freed.bytes, 90);
    assert!(freed.exact());
}

#[test]
fn a_partial_reading_on_either_side_bounds_the_difference_its_own_way() {
    let freed = apt_freed(CacheSize::AtLeast(100), Some(CacheSize::Exact(10)));
    assert!(freed.at_least && !freed.up_to);
    let freed = apt_freed(CacheSize::Exact(100), Some(CacheSize::AtLeast(10)));
    assert!(freed.up_to && !freed.at_least);
    let freed = apt_freed(CacheSize::AtLeast(100), Some(CacheSize::AtLeast(10)));
    assert!(freed.up_to && freed.at_least);
}

#[test]
fn apt_clean_not_measured_again_freed_at_most_what_was_there() {
    let freed = apt_freed(CacheSize::Exact(100), None);
    assert_eq!(freed.bytes, 100);
    assert!(freed.up_to && !freed.at_least);
    // Only a lower bound was there to begin with: off either way.
    let freed = apt_freed(CacheSize::AtLeast(100), None);
    assert!(freed.up_to && freed.at_least);
}

#[test]
fn a_package_frees_up_to_its_installed_size() {
    let freed = package_freed(Some(4096));
    assert_eq!(freed.bytes, 4096);
    assert!(freed.up_to && !freed.at_least);
    let unknown = package_freed(None);
    assert!(unknown.at_least && !unknown.up_to && unknown.bytes == 0);
}
