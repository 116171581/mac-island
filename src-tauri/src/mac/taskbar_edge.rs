//! The top-edge bars the island keeps clear of: the macOS menu bar.

use super::{
    types::HWND,
    window,
};

/// A bar's screen rectangle in physical pixels: `(left, top, right, bottom)`.
pub(crate) type TaskbarRect = (i32, i32, i32, i32);

/// The window level the menu bar is drawn at.
const MENU_BAR_LAYER: i32 = 24;

/// The menu bars of every display, so the island anchors below them.
pub(crate) fn top_taskbar_candidates() -> Vec<TaskbarRect> {
    let displays = window::displays();
    window::cached_list()
        .into_iter()
        .filter(|entry| entry.layer == MENU_BAR_LAYER && entry.onscreen)
        .filter_map(|entry| {
            let (left, top, right, bottom) = (entry.rect.left, entry.rect.top, entry.rect.right, entry.rect.bottom);
            let height = bottom - top;
            let display = displays.iter().find(|display| {
                // The bar sits at the top of its display and spans most of its width.
                (top - display.top).abs() <= 2 && (right - left) * 2 >= (display.right - display.left)
            })?;
            (height > 0 && height <= 80).then_some((left, top, right, bottom))
                .filter(|_| display.top == top)
        })
        .collect()
}

/// What the log records about the top edge of the screen.
pub(crate) fn diagnostic_state() -> (&'static str, bool) {
    ("menu_bar", false)
}

/// Raises the island above other floating windows without stealing the focus.
pub(crate) fn raise_topmost(window: HWND) {
    let Some(pointer) = window::native_pointer(window) else {
        return;
    };
    // `NSFloatingWindowLevel` is 3; the menu bar sits at 24 and stays above.
    const FLOATING_LEVEL: isize = 3;
    // SAFETY: `pointer` is this process's live NSWindow and the call takes a plain value.
    let _: () = unsafe { objc2::msg_send![pointer, setLevel: FLOATING_LEVEL] };
}
