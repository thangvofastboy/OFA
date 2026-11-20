//! Renaming a tab from the phone: the name it may send. The desktop's rename
//! box trims the name and refuses an empty one but sets no limit, so the
//! limit and the control-character refusal are this route's own: a phone
//! cannot put a newline or an escape into a tab strip.
use serde_json::Value;

/// The longest tab name, in characters, the phone may send.
pub(super) const MAX_TAB_NAME: usize = 64;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum Error {
    #[error("name must not contain control characters")]
    Control,
    #[error("name must not be empty")]
    Empty,
    #[error("Send {{\"tab_id\", \"name\"}}")]
    Missing,
    #[error("name must be at most 64 characters")]
    TooLong,
}

/// The trimmed name in `value`, the request's `name`.
pub(super) fn name(value: Option<&Value>) -> Result<String, Error> {
    let name = value.and_then(Value::as_str).ok_or(Error::Missing)?.trim();
    if name.is_empty() {
        return Err(Error::Empty);
    }
    if name.chars().any(char::is_control) {
        return Err(Error::Control);
    }
    if name.chars().count() > MAX_TAB_NAME {
        return Err(Error::TooLong);
    }
    Ok(name.to_owned())
}
