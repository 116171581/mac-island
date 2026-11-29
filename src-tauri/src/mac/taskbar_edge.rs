//! The top-edge bars the island keeps clear of: the macOS menu bar.

use super::{
    coords, ffi, objc,
    types::HWND,
    window,
};

/// A bar's screen rectangle in physical pixels: `(left, top, right, bottom)`.
pub(crate) type TaskbarRect = (i32, i32, i32, i32);

/// The window level the menu bar is drawn at.
const MENU_BAR_LAYER: i32 = 24;

/// Tallest bar still read as a menu bar, in points (the tallest real one is ~40).
const MAX_MENU_BAR_HEIGHT: i32 = 80;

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
            // The window list and the display bounds are both in points, while the island's
            // geometry is in physical pixels: this comparison stays in points and the bar that
            // wins converts, or the island's inset lands at half its real height on a 2x display.
            if height <= 0 || height > MAX_MENU_BAR_HEIGHT || display.top != top {
                return None;
            }
            let host = coords::rect_to_host(ffi::CGRect::new(
                f64::from(left),
                f64::from(top),
                f64::from(right - left),
                f64::from(height),
            ));
            Some((host.left, host.top, host.right, host.bottom))
        })
        .collect()
}

/// What the log records about the top edge of the screen.
pub(crate) fn diagnostic_state() -> (&'static str, bool) {
    ("menu_bar", false)
}

/// Whether the work area's own top reservation is the bar to keep clear of. The menu bar is the
/// only thing macOS can put there, and its height is in the work area from the moment the display
/// answers — the window list lags behind by a wake-up (or is empty when the app starts while the
/// display sleeps), which used to leave the island sitting inside the menu bar.
pub(crate) fn work_area_reserves_top() -> bool {
    true
}

/// Raises the island above other floating windows without stealing the focus.
pub(crate) fn raise_topmost(window: HWND) {
    // The cursor loop and the monitor-following loop call this from their own threads, and the
    // window level change has to happen on the main one (see `objc::on_main_thread`). Naming
    // the window again there also keeps a window that is already gone from being touched.
    objc::on_main_thread(move || {
        let Some(pointer) = window::native_pointer(window) else {
            return;
        };
        // `NSFloatingWindowLevel` is 3; the menu bar sits at 24 and stays above.
        const FLOATING_LEVEL: isize = 3;
        // SAFETY: `pointer` is this process's live NSWindow and the call takes a plain value.
        let _: () = unsafe { objc2::msg_send![pointer, setLevel: FLOATING_LEVEL] };
    });
}
