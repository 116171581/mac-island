//! Keeping the rest windows out of screen captures.
//!
//! Windows asks the compositor to hide a window from captures
//! (`SetWindowDisplayAffinity`); macOS hides a window the same way the glass capture
//! does, by setting its sharing type, and the rest windows are ordinary windows the
//! capture already skips because they belong to this process.

use super::types::HWND;

/// Hides every rest window from screen captures.
pub(crate) fn protect_all(windows: &[HWND]) -> Result<(), String> {
    for window in windows {
        super::desktop_duplication::exclude_from_capture(*window, true);
    }
    Ok(())
}

/// macOS keeps the windows' own order; there is nothing to maintain.
pub(crate) fn maintain_order(_windows: &[HWND]) -> Result<(), String> {
    Ok(())
}

/// Puts the rest windows back into captures.
pub(crate) fn reveal(windows: &[HWND]) -> Result<(), String> {
    for window in windows {
        super::desktop_duplication::exclude_from_capture(*window, false);
    }
    Ok(())
}
