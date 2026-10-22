//! `[right_bar]`: a narrow strip on the window's right edge with one-click
//! access to a few features. Off by default, and hidden in zen mode.
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct RightBar {
    pub show: bool,
}
