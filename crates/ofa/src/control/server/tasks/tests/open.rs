//! `task open ID` answers an id the Tasks view cannot find as `not_found`
//! (exit 5).
use super::*;

#[test]
fn an_unknown_id_is_not_found() {
    assert_eq!(
        code(&refusal(&tasks::Error::NotFound { id: 9 })),
        ErrorCode::NotFound
    );
    assert_eq!(
        crate::control::client::status(&crate::Error::ControlRejected {
            code: ErrorCode::NotFound,
            message: String::new(),
        }),
        crate::control::client::exit::NOT_FOUND
    );
}
