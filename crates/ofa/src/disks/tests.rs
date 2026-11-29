#![allow(clippy::unwrap_used)]

use super::*;

fn mount(point: &str, file_system: &str) -> Mount {
    Mount {
        available: 10,
        file_system: file_system.to_owned(),
        mount_point: PathBuf::from(point),
        name: point.to_owned(),
        total: 100,
    }
}

mod mounts;
