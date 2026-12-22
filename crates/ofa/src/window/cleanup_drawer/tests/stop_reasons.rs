//! Why a unit was not wholly stopped, and why a toolchain was kept, in the
//! drawer's words, which go through the translation table.
use super::*;

#[cfg(target_os = "linux")]
#[test]
fn a_partial_stop_says_how_many_went_through_the_translation() {
    use crate::cleanup::{RemoveError, StopError};
    let partial = |source| {
        cleanup::Reason::Failed(RemoveError::Stop(StopError::Partial {
            stopped: 1,
            total: 3,
            source,
        }))
    };
    assert_eq!(reasons::text(&partial(None)), "Stopped 1 of 3 containers");
    let failed = reasons::text(&partial(Some(Box::new(cleanup::Error::Cancelled))));
    assert!(
        failed.starts_with("Failed: Stopped 1 of 3 containers: "),
        "{failed}"
    );
}

#[test]
fn a_running_rust_tool_has_its_own_reason() {
    let text = reasons::text(&cleanup::Reason::Changed(
        cleanup::Changed::ToolchainRunning,
    ));
    assert_eq!(text, "A Rust tool is running now");
}
