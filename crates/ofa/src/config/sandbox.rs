//! `[sandbox]`: the container a gate's check command runs in. Setting `image`
//! turns it on; the caps are optional.
use crate::devcontainer::Sandbox;
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct SandboxConfig {
    pub image: Option<String>,
    pub memory_mb: Option<u64>,
    pub cpus: Option<f32>,
}

impl SandboxConfig {
    /// The sandbox the table asks for, or none when it names no image. An
    /// image starting with `-` would reach `docker run` as an option, such as
    /// `--privileged`, so it is no image.
    pub(crate) fn sandbox(&self) -> Option<Sandbox> {
        let image = self.image.as_deref()?.trim();
        (!image.is_empty() && !image.starts_with('-')).then(|| Sandbox {
            image: image.to_owned(),
            memory_mb: self.memory_mb,
            cpus: self.cpus,
        })
    }
}
