//! A cancel whose confirm another dialog would hide answers `window_busy`
//! (exit 6), as one refused before the read does.
use super::*;

#[test]
fn a_dialog_opened_during_the_read_is_window_busy() {
    assert_eq!(
        code(&refusal(&tasks::Error::DialogOpen)),
        ErrorCode::WindowBusy
    );
}
