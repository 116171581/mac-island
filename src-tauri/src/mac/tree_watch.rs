//! Whether a folder tree may have changed since the last look, so a poll can skip listing
//! and stat-ing hundreds of files that did not change.
//!
//! Windows waits on `FindFirstChangeNotificationW`; the equivalent macOS facility is FSEvents,
//! which needs a run-loop source and a callback for every watched tree. The only thing the
//! caller does with the answer is decide whether to list the tree again, and the caller already
//! rescans on a timer in case a notification was missed, so this implementation compares the
//! folder's own modification time instead: one `stat`, no run loop, no watcher thread. Creating,
//! deleting or renaming an entry moves that time; a write inside an existing file does not,
//! which is exactly the case the caller's timed rescan covers.

use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// A change marker on a folder: entries created, deleted or renamed inside it.
pub(crate) struct TreeWatch {
    dir: PathBuf,
    stamp: Option<SystemTime>,
}

impl TreeWatch {
    /// `None` when the folder does not exist or cannot be read.
    pub(crate) fn new(dir: &Path) -> Option<Self> {
        let stamp = modified(dir)?;
        Some(Self { dir: dir.to_path_buf(), stamp: Some(stamp) })
    }

    /// Whether something changed since the watch started or since the last `Some(true)`.
    /// `None` when the folder went away, which drops the watch.
    pub(crate) fn take_changed(&mut self) -> Option<bool> {
        let current = modified(&self.dir)?;
        let changed = self.stamp != Some(current);
        self.stamp = Some(current);
        Some(changed)
    }
}

fn modified(dir: &Path) -> Option<SystemTime> {
    fs::metadata(dir).ok().and_then(|metadata| metadata.modified().ok())
}
