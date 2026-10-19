use super::*;
use crate::company::{Mode, Tuning};

mod pick;
mod skills;

pub(super) fn member(tuning: Tuning) -> Member {
    Member {
        host: None,
        id: "ada".into(),
        kind: None,
        model: None,
        name: "Ada".into(),
        persona: None,
        reports_to: None,
        role: "dev".into(),
        tuning,
    }
}

pub(super) fn auto() -> Tuning {
    Tuning {
        mode: Mode::Auto,
        ..Tuning::default()
    }
}

pub(super) fn work(title: &str) -> Work {
    Work {
        title: title.into(),
        role: "dev".into(),
        ..Work::default()
    }
}
