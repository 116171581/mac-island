//! Visible top-level window rectangles, for the screenshot tool's window snapping.

use super::{
    types::HWND,
    window,
};

/// A candidate snapping area, in physical pixels.
#[derive(Clone, Copy)]
pub(crate) struct WindowRect {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

/// The visible windows' rectangles, front to back; anything too small is left out.
pub(crate) fn visible_window_rects(exclude: Option<HWND>) -> Vec<WindowRect> {
    let excluded = exclude.and_then(|window| window.number());
    window::cached_list()
        .into_iter()
        .filter(|entry| {
            entry.layer == 0
                && entry.onscreen
                && Some(entry.number) != excluded
                && entry.title != "Notification Center"
        })
        .filter_map(|entry| {
            let rect = WindowRect {
                left: entry.rect.left,
                top: entry.rect.top,
                right: entry.rect.right,
                bottom: entry.rect.bottom,
            };
            (rect.right - rect.left >= 16 && rect.bottom - rect.top >= 16).then_some(rect)
        })
        .collect()
}
