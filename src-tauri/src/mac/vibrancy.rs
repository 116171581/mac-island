//! The glass materials' live backdrop on macOS: the window server's own blur behind the page.
//!
//! The Windows build sends the page a blurred picture of what is behind the island
//! (island/glass_capture/backdrop.rs), which needs a screen capture for every frame it shows and
//! keeps the system's screen-recording indicator lit while it runs (2026-11-29, owner: 一直说这个
//! 应用在读取我的屏幕). macOS blurs behind a window itself: one `NSVisualEffectView` under the page
//! gives the same live backdrop with no capture, no permission, no indicator and no per-frame cost.
//!
//! The view is a rounded box the size of the island, kept behind everything else in the window so
//! the page's tint, wash and grain draw over it, and it stays blurred while the app is not front
//! (`state = active`). Its top corners stay square while the island hugs the top edge, where
//! IslandShell.css squares them too, and they are read back from the island's own radii.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};

use objc2::runtime::AnyObject;
use tauri::WebviewWindow;

use super::{ffi, objc};
use crate::platform::{types::HWND, window};

/// `NSVisualEffectMaterialUnderWindowBackground`: the light material the system blurs a window
/// with, and `NSVisualEffectMaterialHUDWindow`: its dark counterpart, for the dark island tone.
const MATERIAL_LIGHT: isize = 12;
const MATERIAL_DARK: isize = 8;
/// `NSVisualEffectBlendingModeBehindWindow`: sample the desktop behind the window, not the page.
const BEHIND_WINDOW: isize = 0;
/// `NSVisualEffectStateActive`: stay blurred whether or not the application is front.
const STATE_ACTIVE: isize = 1;
/// `NSWindowBelow`: how the blur view is added, under the page and its background.
const BELOW: isize = -1;
/// `kCALayerMinXMinYCorner` / `MaxXMinYCorner` / `MinXMaxYCorner` / `MaxXMaxYCorner`.
const CORNER_TOP_LEFT: usize = 1 << 0;
const CORNER_TOP_RIGHT: usize = 1 << 1;
const CORNER_BOTTOM_LEFT: usize = 1 << 2;
const CORNER_BOTTOM_RIGHT: usize = 1 << 3;
/// How far inside the island's own box the blur sits. The island's 1px rim is drawn on that edge,
/// and a blur box a hair too large shows a blurred crescent outside its rounded corners.
const INSET: f64 = 1.0;
/// How faint the blur gets at the setting's lowest: the material's own radius is fixed, so a
/// weaker blur is a fainter one, with more of the clear desktop showing through.
const MIN_ALPHA: f64 = 0.35;

/// The island's box in its window, in points from the window's top-left corner, with the island's
/// own corner radii (0 on top while it hugs the top edge).
#[derive(Clone, Copy, Debug)]
pub(crate) struct IslandBox {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) radius_top: f64,
    pub(crate) radius_bottom: f64,
}

/// The blur view in place, with the window number it belongs to (this app only ever blurs the
/// island, but a second window would otherwise take the first one's view).
static VIEW: Mutex<Option<(u32, usize)>> = Mutex::new(None);
/// Whether the blur is on screen, for the diagnostics log: the page sends the box again on every
/// change while the island animates, so only the moment it appears and disappears is worth a line.
static SHOWING: AtomicBool = AtomicBool::new(false);

/// Shows the blur behind `region`, moves it, or hides it with `None`. `strength` is the blur
/// setting (0–100) and `light_tone` the island's own tone, which picks the material.
pub(crate) fn apply(window: &WebviewWindow, region: Option<IslandBox>, strength: u8, light_tone: bool) -> Result<bool, String> {
    let handle = window::handle(window)?;
    let alpha = MIN_ALPHA + (1.0 - MIN_ALPHA) * (f64::from(strength.min(100)) / 100.0);
    let material = if light_tone { MATERIAL_LIGHT } else { MATERIAL_DARK };
    // AppKit only takes view changes on the main thread (objc.rs); a command arrives on it, and
    // the same call from anywhere else is queued rather than dropped.
    objc::on_main_thread(move || {
        if objc::guarded(|| show(handle, region, alpha, material)).is_none() {
            // A missing or renamed AppKit call: the page keeps its tint, and the log says why.
            log(&[("state", "failed")]);
        }
    });
    Ok(true)
}

/// Takes the blur view (and with it the backdrop) back out of the window.
pub(crate) fn clear(window: &WebviewWindow) {
    let Ok(handle) = window::handle(window) else {
        return;
    };
    objc::on_main_thread(move || {
        let _ = objc::guarded(|| {
            if let Some(view) = remembered(handle) {
                // SAFETY: `view` is the blur view this module added to the window; AppKit owns it
                // and the call only takes a plain boolean.
                let _: () = unsafe { objc2::msg_send![view, setHidden: true] };
            }
            if SHOWING.swap(false, Ordering::Relaxed) {
                log(&[("state", "hidden")]);
            }
        });
    });
}

/// Hides the view or moves it to `region` and unhides it. Runs on the main thread, inside
/// [`objc::guarded`], so a renamed selector costs one missing backdrop instead of the app.
fn show(handle: HWND, region: Option<IslandBox>, alpha: f64, material: isize) {
    let Some(view) = view_for(handle) else {
        return;
    };
    // SAFETY: `view` is the NSVisualEffectView this module owns; the argument is one of its
    // materials, a plain integer.
    let _: () = unsafe { objc2::msg_send![view, setMaterial: material] };
    let Some(region) = region else {
        // SAFETY: as above; hiding a view takes a boolean and touches nothing the page reads.
        let _: () = unsafe { objc2::msg_send![view, setHidden: true] };
        if SHOWING.swap(false, Ordering::Relaxed) {
            log(&[("state", "hidden")]);
        }
        return;
    };
    let Some(pointer) = window::native_pointer(handle) else {
        return;
    };
    // SAFETY: `pointer` is this process's live NSWindow, and `contentView` returns a view it owns.
    let content: *mut AnyObject = unsafe { objc2::msg_send![pointer, contentView] };
    if content.is_null() {
        return;
    }
    // SAFETY: `content` is that view; `bounds` and `isFlipped` are plain reads of it.
    let (bounds, flipped): (ffi::CGRect, bool) = unsafe { (objc2::msg_send![content, bounds], objc2::msg_send![content, isFlipped]) };
    let width = (region.width - INSET * 2.0).max(1.0);
    let height = (region.height - INSET * 2.0).max(1.0);
    // The page's y grows downwards from the window's top; an unflipped AppKit view counts upwards
    // from the bottom of the content area.
    let top = if flipped { region.top + INSET } else { bounds.size.height - region.top - region.height + INSET };
    let frame = ffi::CGRect::new(region.left + INSET, top, width, height);
    // A single radius for the layer: the island's two are its top and bottom pair, and the square
    // pair is kept square through `maskedCorners` the same way CSS keeps it.
    let radius = region.radius_top.max(region.radius_bottom).min(width / 2.0).min(height / 2.0);
    let mut corners: usize = 0;
    if region.radius_top > 0.5 {
        corners |= CORNER_TOP_LEFT | CORNER_TOP_RIGHT;
    }
    if region.radius_bottom > 0.5 {
        corners |= CORNER_BOTTOM_LEFT | CORNER_BOTTOM_RIGHT;
    }
    // SAFETY: `view` is the live effect view; a frame, an alpha and a boolean are plain values.
    let _: () = unsafe { objc2::msg_send![view, setFrame: frame] };
    // SAFETY: as above.
    let _: () = unsafe { objc2::msg_send![view, setAlphaValue: alpha] };
    // SAFETY: the view is layer-backed (it is inside a layer-backed window); `layer` returns the
    // layer AppKit made for it.
    let layer: *mut AnyObject = unsafe { objc2::msg_send![view, layer] };
    if !layer.is_null() {
        // SAFETY: `layer` is that layer of this view; a radius and a corner mask are plain values.
        let _: () = unsafe { objc2::msg_send![layer, setCornerRadius: radius] };
        // SAFETY: as above.
        let _: () = unsafe { objc2::msg_send![layer, setMaskedCorners: corners] };
        // SAFETY: as above: this one clips the view's own corners.
        let _: () = unsafe { objc2::msg_send![layer, setMasksToBounds: true] };
    }
    // SAFETY: as above; showing a view takes a boolean.
    let _: () = unsafe { objc2::msg_send![view, setHidden: false] };
    if !SHOWING.swap(true, Ordering::Relaxed) {
        let size = format!("{}x{}", frame.size.width.round(), frame.size.height.round());
        let radius = format!("{radius:.0}");
        log(&[("state", "shown"), ("size", &size), ("radius", &radius)]);
    }
}

/// One line about the native backdrop, in the same diagnostics log the capture path writes to.
fn log(fields: &[(&str, &str)]) {
    crate::app_log::event(crate::app_log::Category::Island, "glass_backdrop", fields);
}

/// The blur view for `handle`, made and put under the page the first time it is asked for.
fn view_for(handle: HWND) -> Option<*mut AnyObject> {
    if let Some(view) = remembered(handle) {
        return Some(view);
    }
    let number = handle.number()?;
    let pointer = window::native_pointer(handle)?;
    let class = objc::class("NSVisualEffectView")?;
    // SAFETY: `NSVisualEffectView` is an AppKit class; `alloc` hands back a new uninitialized
    // instance owned by this function until `addSubview:` retains it.
    let view: *mut AnyObject = objc::guarded(|| unsafe { objc2::msg_send![class, alloc] })?;
    // SAFETY: `view` is that instance; `init` returns the same object, initialized.
    let view: *mut AnyObject = objc::guarded(|| unsafe { objc2::msg_send![view, init] })?;
    if view.is_null() {
        return None;
    }
    // SAFETY: `view` is the live view; each call below sets a plain property of it.
    let _: () = objc::guarded(|| unsafe { objc2::msg_send![view, setBlendingMode: BEHIND_WINDOW] })?;
    // SAFETY: as above.
    let _: () = objc::guarded(|| unsafe { objc2::msg_send![view, setState: STATE_ACTIVE] })?;
    // The layer carries the island's rounded corners; a view without one ignores them.
    // SAFETY: as above.
    let _: () = objc::guarded(|| unsafe { objc2::msg_send![view, setWantsLayer: true] })?;
    // SAFETY: `pointer` is this process's live NSWindow and `contentView` the view it owns.
    let content: *mut AnyObject = objc::guarded(|| unsafe { objc2::msg_send![pointer, contentView] })?;
    if content.is_null() {
        return None;
    }
    // SAFETY: `content` is that view and `view` the effect view this module just made; AppKit
    // retains the subview, and `NSWindowBelow` puts it under the page.
    let _: () = objc::guarded(|| unsafe {
        objc2::msg_send![content, addSubview: view, positioned: BELOW, relativeTo: std::ptr::null_mut::<AnyObject>()]
    })?;
    if let Ok(mut state) = VIEW.lock() {
        *state = Some((number, view as usize));
    }
    Some(view)
}

/// The view remembered for this window, if it is still the one in place.
fn remembered(handle: HWND) -> Option<*mut AnyObject> {
    let number = handle.number()?;
    let stored = VIEW.lock().ok().and_then(|state| *state)?;
    (stored.0 == number && stored.1 != 0).then_some(stored.1 as *mut AnyObject)
}
