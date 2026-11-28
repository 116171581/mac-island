//! Screen coordinates.
//!
//! Core Graphics reports points; the island's geometry (which comes from Tauri's
//! monitors) works in physical pixels, exactly like it does on Windows. Everything
//! crossing between the two spaces goes through this module.

use super::{ffi, types::RECT};

/// Physical pixels per point for the display the point sits on.
fn scale_at(x: f64, y: f64) -> f64 {
    if let Some((display, bounds)) = ffi::display_for_point(x, y) {
        return scale_of(display, bounds);
    }
    // SAFETY: a plain display query.
    let display = unsafe { ffi::CGMainDisplayID() };
    // SAFETY: the main display always exists.
    scale_of(display, unsafe { ffi::CGDisplayBounds(display) })
}

fn scale_of(display: ffi::CGDirectDisplayID, bounds: ffi::CGRect) -> f64 {
    if bounds.size.width <= 0.0 {
        return 1.0;
    }
    // The backing size only comes from the display mode: `CGDisplayPixelsWide` reports the mode's
    // size in points, so HiDPI is invisible to it and every conversion would read as 1:1 here.
    // SAFETY: a plain display query; the mode is owned here and released just below.
    let mode = unsafe { ffi::CGDisplayCopyDisplayMode(display) };
    if mode.is_null() {
        return 1.0;
    }
    // SAFETY: both are plain queries on the live mode.
    let (pixels, points) = unsafe { (ffi::CGDisplayModeGetPixelWidth(mode), ffi::CGDisplayModeGetWidth(mode)) };
    // SAFETY: the mode came from the copy above and is no longer used.
    unsafe { ffi::CFRelease(mode.cast_const()) };
    if pixels == 0 || points == 0 {
        return 1.0;
    }
    pixels as f64 / points as f64
}

/// A point from Core Graphics, in the physical pixels the island's geometry uses.
pub(crate) fn point_to_host(point: ffi::CGPoint) -> (i32, i32) {
    let scale = scale_at(point.x, point.y);
    ((point.x * scale).round() as i32, (point.y * scale).round() as i32)
}

/// A rectangle from the window list, in the physical pixels the island's geometry uses.
pub(crate) fn rect_to_host(rect: ffi::CGRect) -> RECT {
    let scale = scale_at(rect.origin.x + rect.size.width / 2.0, rect.origin.y + rect.size.height / 2.0);
    RECT {
        left: (rect.origin.x * scale).round() as i32,
        top: (rect.origin.y * scale).round() as i32,
        right: ((rect.origin.x + rect.size.width) * scale).round() as i32,
        bottom: ((rect.origin.y + rect.size.height) * scale).round() as i32,
    }
}

/// A physical-pixel rectangle back in the points Core Graphics captures in.
pub(crate) fn host_to_point_rect(rect: (i32, i32, i32, i32)) -> ffi::CGRect {
    let (left, top, right, bottom) = rect;
    let scale = scale_at(f64::from(left), f64::from(top));
    ffi::CGRect::new(
        f64::from(left) / scale,
        f64::from(top) / scale,
        f64::from(right - left).max(1.0) / scale,
        f64::from(bottom - top).max(1.0) / scale,
    )
}
