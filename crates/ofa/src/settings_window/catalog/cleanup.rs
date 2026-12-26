//! The Clean up page's rows, in page order.
use super::{Entry, Section, entry};
use crate::i18n::trk;

pub(super) const ENTRIES: &[Entry] = &[
    entry(
        Section::Cleanup,
        "cleanup-after-scan",
        trk("After a scan"),
        trk(
            "Deletes what the AI picks as safe after a scan you start, following a short countdown you can stop.",
        ),
    ),
    entry(
        Section::Cleanup,
        "cleanup-schedule",
        trk("Schedule"),
        trk("Scans and cleans up on its own. A missed run happens once, soon after OFA starts."),
    ),
    entry(
        Section::Cleanup,
        "cleanup-delay",
        trk("Countdown (seconds)"),
        trk("How long a scheduled clean up waits before it deletes, 10 to 600."),
    ),
    entry(
        Section::Cleanup,
        "cleanup-max-gib",
        trk("Most per run (GiB)"),
        trk("The most one automatic clean up deletes, 1 to 4096."),
    ),
    entry(
        Section::Cleanup,
        "cleanup-ssh",
        trk("Connected SSH devices"),
        trk("The automatic clean ups also run on connected SSH devices, with the same limits."),
    ),
    entry(
        Section::Cleanup,
        "cleanup-docker-idle",
        trk("Idle after (hours)"),
        trk("Awake hours a container must stay quiet before the drawer offers to stop it."),
    ),
    entry(
        Section::Cleanup,
        "cleanup-docker-uptime",
        trk("Long running after (days)"),
        trk("Days a container must be up before the drawer offers it as long running."),
    ),
    entry(
        Section::Cleanup,
        "cleanup-docker-keep",
        trk("Never offer to stop"),
        trk("Container or compose project names, comma separated."),
    ),
];
