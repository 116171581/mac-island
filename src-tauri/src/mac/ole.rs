//! Dragging files out of the island.

use std::path::Path;

use super::types::HWND;

/// Why a drag-out cannot start here; the clipboard history reports it to the page.
pub(crate) const DRAG_UNSUPPORTED: &str = "macOS 版本暂不支持把文件拖到其他应用";

/// What the drop target did with the dragged files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DragOutcome {
    Copied,
    Moved,
    Linked,
    /// Cancelled, refused, or a move the target finished itself.
    None,
}

/// Starts a drag of `paths` out of `window`.
///
/// The AppKit drag session needs a view and a main-thread run loop the island does not
/// hand out yet; the shelf reports this as an unsupported action instead.
pub(crate) fn drag_files(_window: HWND, _paths: &[impl AsRef<Path>]) -> Result<DragOutcome, String> {
    Err(DRAG_UNSUPPORTED.to_string())
}
