//! Changing the `[autopilot]` table: what the supervised autopilot proposes
//! and how. Its mode is not here; the ledger keeps it, so a file edit never
//! turns the autopilot on.
use super::{Misfit, child_table};
use toml_edit::{Table, value};

/// An `[autopilot]` setting the Settings page changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AutopilotField {
    // keep-sorted start
    AllowMerge,
    MaxConcurrent,
    MergeMethod,
    ReadyLabels,
    SnoozeMinutes,
    // keep-sorted end
}

impl AutopilotField {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::AllowMerge => "allow_merge",
            Self::MaxConcurrent => "max_concurrent",
            Self::MergeMethod => "merge_method",
            Self::ReadyLabels => "ready_labels",
            Self::SnoozeMinutes => "snooze_minutes",
        }
    }
}

/// Sets `field` to `text`; `None` removes it so its default applies. Ready
/// labels are comma-separated; an empty list is kept as written, since it
/// means no issue is ready.
pub(super) fn apply(
    root: &mut Table,
    field: AutopilotField,
    text: Option<&str>,
) -> Result<(), Misfit> {
    let table = child_table(root, "autopilot")?;
    let key = field.key();
    let Some(text) = text.map(str::trim) else {
        table.remove(key);
        return Ok(());
    };
    let item = match field {
        AutopilotField::AllowMerge => value(text.parse::<bool>().map_err(|_| Misfit)?),
        AutopilotField::MaxConcurrent | AutopilotField::SnoozeMinutes => {
            value(text.parse::<i64>().map_err(|_| Misfit)?)
        }
        AutopilotField::ReadyLabels => {
            let labels: toml_edit::Array = text
                .split(',')
                .map(str::trim)
                .filter(|label| !label.is_empty())
                .collect();
            value(labels)
        }
        AutopilotField::MergeMethod => value(text),
    };
    table.insert(key, item);
    Ok(())
}
