//! `[undo] patterns`: extra text that marks a command as risky, on top of the
//! built-in list. A risky gate check gets a restore point before it runs.
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Undo {
    pub patterns: Vec<String>,
}
