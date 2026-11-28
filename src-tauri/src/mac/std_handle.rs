//! The process's standard error and the local clock, for the diagnostic log.
//!
//! A windowed app has no console, so `eprintln!` and panic messages are lost unless
//! standard error points somewhere else: on macOS the pipe's write end is duplicated
//! onto file descriptor 2.

use std::os::fd::AsRawFd;

extern "C" {
    fn dup2(old_descriptor: i32, new_descriptor: i32) -> i32;
}

/// Points standard error at `target`. The caller keeps `target` open for good.
pub(crate) fn redirect_stderr(target: &impl AsRawFd) -> bool {
    // SAFETY: both descriptors are open, and `dup2` only replaces the second one.
    unsafe { dup2(target.as_raw_fd(), 2) != -1 }
}

/// The local date and time as `2026-11-18 20:31:05.123`.
pub(crate) fn local_timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string()
}
