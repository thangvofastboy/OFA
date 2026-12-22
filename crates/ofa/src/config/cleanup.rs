//! `[cleanup]`: which running Docker containers the cleanup drawer may offer
//! to stop. Offering only ever stops a container; it never removes one.
//!
//! Like other sections, a value that cannot be right refuses the file: a
//! threshold of 0, or a keep name Docker could not have given a container or
//! compose project.
use serde::{Deserialize, Deserializer, de::Error as _};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Cleanup {
    /// Awake hours a container must stay quiet (CPU and network) before it
    /// is offered as idle; 24 when unset.
    #[serde(deserialize_with = "at_least_one")]
    pub(crate) docker_idle_hours: u64,
    /// Container or compose project names never offered to stop.
    #[serde(deserialize_with = "names")]
    pub(crate) docker_keep: Vec<String>,
    /// Days a container must have been up before it is offered as long
    /// running; 14 when unset.
    #[serde(deserialize_with = "at_least_one")]
    pub(crate) docker_max_uptime_days: u64,
}

impl Default for Cleanup {
    fn default() -> Self {
        Self {
            docker_idle_hours: 24,
            docker_keep: Vec::new(),
            docker_max_uptime_days: 14,
        }
    }
}

fn at_least_one<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    match u64::deserialize(deserializer)? {
        0 => Err(D::Error::custom("a [cleanup] threshold must be at least 1")),
        value => Ok(value),
    }
}

fn names<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    let names = Vec::<String>::deserialize(deserializer)?;
    match names
        .iter()
        .find(|name| !crate::cleanup::valid_docker_name(name))
    {
        Some(name) => Err(D::Error::custom(format!(
            "docker_keep name {name:?} is not a Docker container or compose project name"
        ))),
        None => Ok(names),
    }
}
