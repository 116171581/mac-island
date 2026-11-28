//! Environment and working directory of another process.
//!
//! macOS only exposes those through `sysctl KERN_PROCARGS2`, which needs the other
//! process to be owned by the caller; the island instead reads what it ships itself.

/// Value of `name` in `process_id`'s environment, when it can be read.
pub(crate) fn environment_variable(_process_id: u32, _name: &str) -> Option<String> {
    None
}

/// Working directory of `process_id`, when it can be read.
pub(crate) fn current_directory(_process_id: u32) -> Option<String> {
    None
}
