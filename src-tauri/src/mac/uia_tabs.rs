//! Reading another application's tabs.
//!
//! macOS exposes tabs only through the Accessibility API, which needs the user's
//! permission per application; until that lands, the lookup reports "no tabs".

use super::types::HWND;

/// Reads `window`'s tab titles and asks `choose` which to select.
pub(crate) fn select_tab(_window: HWND, _choose: impl FnOnce(&[String]) -> Option<usize>) -> bool {
    false
}
