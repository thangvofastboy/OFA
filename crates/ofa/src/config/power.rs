//! `[power] profile`: `saver`, `balanced` (the default) or `performance`.
use crate::power::Profile;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Power {
    pub profile: Profile,
}
