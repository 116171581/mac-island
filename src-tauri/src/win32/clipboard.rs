//! Clipboard change notifications (`WM_CLIPBOARDUPDATE`).

use windows::{
    core::Result,
    Win32::{
        Foundation::HWND,
        System::DataExchange::{AddClipboardFormatListener, RemoveClipboardFormatListener},
    },
};

/// Sends `WM_CLIPBOARDUPDATE` to `window` whenever the clipboard changes.
pub(crate) fn add_format_listener(window: HWND) -> Result<()> {
    // SAFETY: takes the HWND by value and fails for invalid windows.
    unsafe { AddClipboardFormatListener(window) }
}

pub(crate) fn remove_format_listener(window: HWND) -> Result<()> {
    // SAFETY: takes the HWND by value; fails harmlessly if not registered.
    unsafe { RemoveClipboardFormatListener(window) }
}

/// Replaces the clipboard with a file list (`CF_HDROP`), the Windows side of
/// `mac/clipboard.rs::set_file_list`.
pub(crate) fn set_file_list(paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let _clipboard = clipboard_win::Clipboard::new_attempts(10)
        .map_err(|error| format!("Failed to open clipboard for files: {error}"))?;
    clipboard_win::raw::set_file_list(paths)
        .map_err(|error| format!("Failed to set clipboard files: {error}"))
}

