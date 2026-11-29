//! Keeping the island out of the application switcher.
//!
//! The island runs as an accessory application (`LSUIElement` in `src-tauri/Info.plist`,
//! kept in place by `set_activation_policy` in `lib.rs`), so it has no Dock icon and never
//! appears in the Command-Tab switcher; nothing has to be rewritten.

use super::types::HWND;

/// Whether the window is (or can be) kept out of the switcher.
pub(crate) fn hide_from_task_switcher(_window: HWND) -> bool {
    true
}
