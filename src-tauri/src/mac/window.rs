//! Window queries and actions.
//!
//! macOS has no `HWND`: every window is named by its Core Graphics window number,
//! which is what `types::HWND` stores. Lists come from `CGWindowListCopyWindowInfo`;
//! single-window reads (the island asks for its own rect ~80 times a second) go
//! through `CGWindowListCreateDescriptionFromArray`, which only describes one window.
//!
//! Coordinates are the ones the rest of the crate already uses: origin at the top
//! left of the main display, y growing downwards.

use std::{
    collections::HashMap,
    sync::atomic::{AtomicU32, Ordering},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use tauri::WebviewWindow;

use super::{
    ffi,
    objc,
    types::{HWND, POINT, RECT},
};

/// One window as the window list describes it.
#[derive(Clone, Debug)]
pub(crate) struct WindowInfo {
    pub(crate) number: u32,
    pub(crate) pid: i32,
    pub(crate) layer: i32,
    /// The frame in screen coordinates: points, the space `cursor_position` reports in too.
    pub(crate) rect: RECT,
    pub(crate) title: String,
    pub(crate) onscreen: bool,
}

/// How long a full window list stays cached; the island polls it from its own thread.
const LIST_TTL: Duration = Duration::from_millis(40);

/// The windows this process owns, by window number: their `NSWindow` pointers, so the
/// fast path and window actions never have to search the system list for them.
fn own_windows() -> &'static Mutex<HashMap<u32, usize>> {
    static OWN: OnceLock<Mutex<HashMap<u32, usize>>> = OnceLock::new();
    OWN.get_or_init(Mutex::default)
}

/// The own window this process last brought forward, 0 for none.
///
/// The window list never lists this process's own windows, so while the island holds the focus
/// no list entry answers "which window is in front". Remembering the one we raised fills that
/// gap for the focus rules (island/focus.rs), which hand the keyboard back only while the island
/// still has it.
fn last_own_foreground() -> &'static AtomicU32 {
    static LAST: AtomicU32 = AtomicU32::new(0);
    &LAST
}

/// The window list read from the system, with when it was read.
type WindowListCache = Mutex<Option<(Instant, Vec<WindowInfo>)>>;

fn list_cache() -> &'static WindowListCache {
    static CACHE: OnceLock<WindowListCache> = OnceLock::new();
    CACHE.get_or_init(Mutex::default)
}

fn describe(entry: ffi::CFDictionaryRef) -> Option<WindowInfo> {
    // SAFETY: 六个键都是 CoreGraphics 的静态字典键，进程生命周期内始终有效；下面只是拿它们读这份
    // 窗口列表给的字典。
    let (number_key, pid_key, layer_key, bounds_key, name_key, onscreen_key) = unsafe {
        (ffi::kCGWindowNumber, ffi::kCGWindowOwnerPID, ffi::kCGWindowLayer, ffi::kCGWindowBounds, ffi::kCGWindowName, ffi::kCGWindowIsOnscreen)
    };
    let number = ffi::dict_int(entry, number_key)?;
    let pid = ffi::dict_int(entry, pid_key)?;
    let layer = ffi::dict_int(entry, layer_key).unwrap_or(0);
    let bounds = ffi::dict_rect(entry, bounds_key)?;
    let title = ffi::dict_string(entry, name_key).unwrap_or_default();
    let onscreen = ffi::dict_bool(entry, onscreen_key).unwrap_or(true);
    Some(WindowInfo {
        number: u32::try_from(number).ok()?,
        pid: i32::try_from(pid).ok()?,
        layer: i32::try_from(layer).unwrap_or(0),
        rect: RECT { left: bounds.left(), top: bounds.top(), right: bounds.right(), bottom: bounds.bottom() },
        title,
        onscreen,
    })
}

/// One of this process's own windows, described by AppKit.
///
/// The window list cannot describe them: `CGWindowListCreateDescriptionFromArray` answers with
/// an empty array for this process (macOS 26), so every read said "no such window" — the island
/// then believed it was invisible, kept the cursor passed through, and never got a mouse event.
/// `NSWindow` has the same two answers, with no list to build.
fn own_info(number: u32) -> Option<WindowInfo> {
    let pointer = own_windows().lock().ok().and_then(|map| map.get(&number).copied())?;
    if pointer == 0 {
        return None;
    }
    let object = pointer as *mut objc2::runtime::AnyObject;
    // SAFETY: `object` is this process's live NSWindow, remembered in `own_windows`; `frame`
    // returns `NSRect` by value and `isVisible` a plain boolean, and neither borrows anything.
    let (frame, onscreen): (ffi::CGRect, bool) =
        unsafe { (objc2::msg_send![object, frame], objc2::msg_send![object, isVisible]) };
    // AppKit counts y upwards from the bottom of the main screen, Core Graphics downwards from
    // its top: the frame arrives with the other origin.
    let main_height = ffi::main_display_height()?;
    let frame = ffi::CGRect::new(
        frame.origin.x,
        main_height - (frame.origin.y + frame.size.height),
        frame.size.width,
        frame.size.height,
    );
    Some(WindowInfo {
        number,
        pid: std::process::id() as i32,
        layer: 0,
        rect: RECT { left: frame.left(), top: frame.top(), right: frame.right(), bottom: frame.bottom() },
        title: String::new(),
        onscreen,
    })
}

/// Describes a single window, without walking the whole system list.
pub(crate) fn lookup(number: u32) -> Option<WindowInfo> {
    // SAFETY: `CFNumberCreate` copies the value out of the live local.
    let value = unsafe { ffi::CFNumberCreate(std::ptr::null(), ffi::NUMBER_SMALL_INT, (&raw const number).cast()) };
    if value.is_null() {
        return None;
    }
    let values = [value as ffi::CFTypeRef];
    // SAFETY: the array is built from one live value with the standard callbacks.
    let array = unsafe { ffi::CFArrayCreate(std::ptr::null(), values.as_ptr(), 1, (&raw const ffi::kCFTypeArrayCallBacks).cast()) };
    // SAFETY: the CFNumber is no longer needed once the array retained it.
    unsafe { ffi::CFRelease(value) };
    if array.is_null() {
        return None;
    }
    // SAFETY: `array` is a live CFArray of window numbers; the description array owns its own values.
    let descriptions = unsafe { ffi::CGWindowListCreateDescriptionFromArray(array) };
    // SAFETY: the input array is owned here.
    unsafe { ffi::CFRelease(array) };
    let descriptions = ffi::CFArrayGuard(descriptions);
    if descriptions.0.is_null() {
        return None;
    }
    // SAFETY: the description array is alive for the call.
    let count = unsafe { ffi::CFArrayGetCount(descriptions.0) };
    if count < 1 {
        return None;
    }
    // SAFETY: index 0 exists in the array.
    describe(unsafe { ffi::CFArrayGetValueAtIndex(descriptions.0, 0) })
}

/// Every on-screen window of every application, front to back, desktop elements left out.
fn system_list() -> Vec<WindowInfo> {
    // SAFETY: a plain list query with no relative window; the result is owned here.
    let raw = ffi::CFArrayGuard(unsafe {
        ffi::CGWindowListCopyWindowInfo(
            ffi::LIST_ON_SCREEN_ONLY | ffi::LIST_EXCLUDE_DESKTOP_ELEMENTS,
            ffi::NULL_WINDOW_ID,
        )
    });
    if raw.0.is_null() {
        return Vec::new();
    }
    // SAFETY: the list is alive for the call.
    let count = unsafe { ffi::CFArrayGetCount(raw.0) };
    let mut windows = Vec::with_capacity(count.max(0) as usize);
    for index in 0..count {
        // SAFETY: every index below `count` is valid.
        if let Some(info) = describe(unsafe { ffi::CFArrayGetValueAtIndex(raw.0, index) }) {
            windows.push(info);
        }
    }
    windows
}

/// The cached system list; the island's loops ask for it far more often than it changes.
pub(crate) fn cached_list() -> Vec<WindowInfo> {
    if let Ok(mut cache) = list_cache().lock() {
        if let Some((fetched, windows)) = cache.as_ref() {
            if fetched.elapsed() < LIST_TTL {
                return windows.clone();
            }
        }
        let windows = system_list();
        *cache = Some((Instant::now(), windows.clone()));
        return windows;
    }
    system_list()
}

/// Where the given window is now, own windows straight from AppKit.
fn info(window: HWND) -> Option<WindowInfo> {
    let number = window.number()?;
    if own_windows().lock().is_ok_and(|map| map.contains_key(&number)) {
        // A window whose `NSWindow` is gone (still being torn down) keeps the list's answer.
        return own_info(number).or_else(|| lookup(number));
    }
    cached_list().into_iter().find(|entry| entry.number == number)
}

/// Registers an `NSWindow` this process owns, so later calls take the fast path.
fn remember(number: u32, pointer: usize) {
    if let Ok(mut map) = own_windows().lock() {
        map.insert(number, pointer);
    }
}

/// The window's `NSWindow` pointer, for the windows this process owns.
pub(crate) fn native_pointer(window: HWND) -> Option<*mut objc2::runtime::AnyObject> {
    let number = window.number()?;
    let pointer = own_windows().lock().ok().and_then(|map| map.get(&number).copied())?;
    if pointer == 0 {
        return None;
    }
    Some(pointer as *mut objc2::runtime::AnyObject)
}

/// The handle the rest of the crate passes around, for one of our own windows.
pub(crate) fn window_handle(window: &WebviewWindow) -> Option<HWND> {
    let pointer = window.ns_window().ok()?;
    if pointer.is_null() {
        return None;
    }
    // SAFETY: `pointer` is the window's live NSWindow; `windowNumber` returns a plain integer.
    let number: isize = unsafe { objc2::msg_send![pointer.cast::<objc2::runtime::AnyObject>(), windowNumber] };
    let number = u32::try_from(number).ok()?;
    remember(number, pointer as usize);
    Some(HWND::from_number(number))
}

/// The native handle of one of our own windows.
///
/// Tauri only exposes `WebviewWindow::hwnd()` on Windows; the shared code asks this
/// function instead so both platforms answer in the same way.
pub(crate) fn handle(window: &WebviewWindow) -> Result<HWND, String> {
    window_handle(window).ok_or_else(|| "the window has no native handle yet".to_string())
}

/// Every top-level window of every application, front to back.
pub(crate) fn for_each_top_level_window(mut visit: impl FnMut(HWND)) -> Result<(), String> {
    for window in cached_list() {
        if window.layer == 0 {
            visit(HWND::from_number(window.number));
        }
    }
    Ok(())
}

/// The window's title; empty without the screen-recording permission for other apps.
pub(crate) fn window_text(window: HWND, capacity: usize) -> String {
    let Some(info) = info(window) else {
        return String::new();
    };
    let mut text = info.title;
    if capacity > 0 && text.chars().count() >= capacity {
        text = text.chars().take(capacity.saturating_sub(1)).collect();
    }
    text
}

/// macOS has no window classes; empty keeps the callers' checks harmless.
pub(crate) fn class_name(_window: HWND) -> String {
    String::new()
}

/// Windows' owned windows have an owner; on macOS the nearest concept is a sheet,
/// which the window list does not expose. Reported as unowned.
pub(crate) fn has_owner(_window: HWND) -> bool {
    false
}

/// Windows' `(style, ex_style)`; macOS callers only use it to spot shell windows.
pub(crate) fn styles(_window: HWND) -> (u32, u32) {
    (0, 0)
}

/// Brings a minimized window back; only this process's windows can be reached.
pub(crate) fn restore_minimized(window: HWND) {
    let Some(pointer) = native_pointer(window) else {
        return;
    };
    // SAFETY: `pointer` is this process's live NSWindow and the call takes no borrowed state.
    unsafe {
        let _: () = objc2::msg_send![pointer, deminiaturize: std::ptr::null_mut::<objc2::runtime::AnyObject>()];
    }
}

/// Shows a window whose application asked for it while in the background.
pub(crate) fn show_async(window: HWND) {
    let Some(info) = info(window) else {
        return;
    };
    activate_pid(info.pid);
}

/// The window's frame, in screen coordinates (points).
pub(crate) fn window_rect(window: HWND) -> Option<RECT> {
    info(window).map(|info| info.rect)
}

/// The whole display the window sits on.
pub(crate) fn monitor_rect(window: HWND) -> Option<RECT> {
    let rect = window_rect(window)?;
    let (_, bounds) = ffi::display_for_rect(ffi::CGRect::new(
        f64::from(rect.left),
        f64::from(rect.top),
        f64::from(rect.right - rect.left).max(1.0),
        f64::from(rect.bottom - rect.top).max(1.0),
    ))?;
    Some(RECT { left: bounds.left(), top: bounds.top(), right: bounds.right(), bottom: bounds.bottom() })
}

/// Whether two windows share a display.
pub(crate) fn share_monitor(a: HWND, b: HWND) -> bool {
    let display_of = |window: HWND| {
        let rect = window_rect(window)?;
        ffi::display_for_rect(ffi::CGRect::new(
            f64::from(rect.left),
            f64::from(rect.top),
            f64::from(rect.right - rect.left).max(1.0),
            f64::from(rect.bottom - rect.top).max(1.0),
        ))
        .map(|(display, _)| display)
    };
    matches!((display_of(a), display_of(b)), (Some(left), Some(right)) if left == right)
}

/// The cursor's position in screen coordinates.
pub(crate) fn cursor_position() -> Option<POINT> {
    let point = ffi::cursor_location()?;
    Some(POINT { x: point.x.round() as i32, y: point.y.round() as i32 })
}

/// Whether the window is on screen.
pub(crate) fn is_visible(window: HWND) -> bool {
    info(window).is_some_and(|info| info.onscreen)
}

/// Whether the window is minimized. The window list does not say; the application
/// being hidden (all its windows gone from the list) is the closest reading.
pub(crate) fn is_minimized(window: HWND) -> bool {
    info(window).is_some_and(|info| !info.onscreen)
}

/// The window's normal (restored) frame; macOS has no separate restore geometry.
pub(crate) fn normal_position(window: HWND) -> Option<RECT> {
    window_rect(window)
}

/// The frontmost application's front window, or an empty handle.
pub(crate) fn foreground_window() -> HWND {
    let Some(pid) = frontmost_pid() else {
        return HWND::default();
    };
    // This process's own windows never appear in the list; the one we last raised is the answer
    // while the focus is ours.
    if pid == std::process::id() as i32 {
        let own = last_own_foreground().load(Ordering::SeqCst);
        if own != 0 {
            return HWND::from_number(own);
        }
    }
    for window in cached_list() {
        if window.pid == pid && window.layer == 0 {
            return HWND::from_number(window.number);
        }
    }
    HWND::default()
}

/// The frontmost application's process id.
pub(crate) fn frontmost_pid() -> Option<i32> {
    objc::guarded(frontmost_pid_unguarded).flatten()
}

fn frontmost_pid_unguarded() -> Option<i32> {
    let class = objc::class("NSWorkspace")?;
    // SAFETY: `NSWorkspace` is a live class and `sharedWorkspace` returns its singleton.
    let workspace: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![class, sharedWorkspace] };
    if workspace.is_null() {
        return None;
    }
    // SAFETY: `frontmostApplication` returns an NSRunningApplication or nil.
    let app: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![workspace, frontmostApplication] };
    if app.is_null() {
        return None;
    }
    // SAFETY: a plain property read on a live application object.
    let pid: i32 = unsafe { objc2::msg_send![app, processIdentifier] };
    Some(pid)
}

/// Applications macOS does not let a background process focus need no permission here;
/// macOS raises windows on request instead of refusing them like Windows does.
pub(crate) fn allow_set_foreground_window(_process_id: u32) {}

/// Tray icons belong to the application, not to a window; nothing to look up.
pub(crate) fn notify_icon_exists(_owner: HWND, _id: u32) -> bool {
    false
}

/// Brings an application to the front.
pub(crate) fn activate_pid(pid: i32) -> bool {
    objc::guarded(|| activate_pid_unguarded(pid)).unwrap_or(false)
}

fn activate_pid_unguarded(pid: i32) -> bool {
    let Some(class) = objc::class("NSRunningApplication") else {
        return false;
    };
    // SAFETY: `runningApplicationWithProcessIdentifier:` returns an application or nil. The
    // shorter `...ProcessId:` spelling is not a selector at all: AppKit answers it with an
    // unrecognized-selector exception, which takes the whole process down.
    let app: *mut objc2::runtime::AnyObject =
        unsafe { objc2::msg_send![class, runningApplicationWithProcessIdentifier: pid] };
    if app.is_null() {
        return false;
    }
    // `NSApplicationActivateAllWindows | NSApplicationActivateIgnoringOtherApps`.
    // SAFETY: a plain property call on a live application object.
    let activated: bool = unsafe { objc2::msg_send![app, activateWithOptions: 1usize | 2usize] };
    activated
}

/// Brings the window's application (and so the window) to the front.
pub(crate) fn bring_to_foreground(window: HWND) -> bool {
    let Some(info) = info(window) else {
        return false;
    };
    let own = info.pid == std::process::id() as i32;
    let number = window.number().unwrap_or(0);
    last_own_foreground().store(if own { number } else { 0 }, Ordering::SeqCst);
    activate_pid(info.pid)
}

/// Same as [`bring_to_foreground`]: macOS has no foreground lock to talk past.
pub(crate) fn force_foreground(window: HWND) -> bool {
    bring_to_foreground(window)
}

/// Whether the window's application took the last action; a stand-in for Windows'
/// "this window may be given the foreground".
pub(crate) fn activate_from_background(window: HWND) -> bool {
    bring_to_foreground(window)
}

/// Whether the window can be clicked: on screen and not a decoration layer.
pub(crate) fn is_interactive(window: HWND) -> bool {
    info(window).is_some_and(|info| info.onscreen && info.layer == 0)
}

/// Bounces the application's Dock icon; the island itself has no Dock entry, so this
/// only reaches applications that do.
pub(crate) fn flash(window: HWND) {
    objc::guarded(|| flash_unguarded(window));
}

fn flash_unguarded(window: HWND) {
    let Some(info) = info(window) else {
        return;
    };
    if info.pid != std::process::id() as i32 {
        return;
    }
    let Some(class) = objc::class("NSApplication") else {
        return;
    };
    // SAFETY: `sharedApplication` returns the running application singleton.
    let app: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![class, sharedApplication] };
    if app.is_null() {
        return;
    }
    // `NSInformationalRequest` is 10; asking twice cancels the first bounce.
    // SAFETY: a plain request on the live application object.
    let _: usize = unsafe { objc2::msg_send![app, requestUserAttention: 10usize] };
}

/// macOS window regions belong to the layered surface; nothing has to be cleared.
pub(crate) fn clear_window_region(_window: HWND) -> bool {
    true
}

/// The show animation is the system's own; it is left alone.
pub(crate) fn disable_show_animation(_window: HWND) -> bool {
    false
}

/// Applies the light/dark appearance to one of our own windows.
pub(crate) fn set_dark_title_bar(window: HWND, dark: bool) -> bool {
    objc::guarded(|| set_dark_title_bar_unguarded(window, dark)).unwrap_or(false)
}

fn set_dark_title_bar_unguarded(window: HWND, dark: bool) -> bool {
    let Some(pointer) = native_pointer(window) else {
        return false;
    };
    let Some(class) = objc::class("NSAppearance") else {
        return false;
    };
    let name = if dark { "NSAppearanceNameDarkAqua" } else { "NSAppearanceNameAqua" };
    let Some(name) = ffi::cf_string(name) else {
        return false;
    };
    // SAFETY: `name` is a live CFString (toll-free bridged to NSString) and the call
    // returns an appearance object or nil.
    let appearance: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![class, appearanceNamed: name] };
    // SAFETY: the appearance object, if any, was retained by the framework.
    unsafe { ffi::CFRelease(name) };
    if appearance.is_null() {
        return false;
    }
    // SAFETY: `pointer` is this process's live NSWindow.
    let _: () = unsafe { objc2::msg_send![pointer, setAppearance: appearance] };
    true
}

/// Every display's bounds, in screen coordinates (points).
pub(crate) fn displays() -> Vec<RECT> {
    ffi::active_displays()
        .into_iter()
        .map(|(_, bounds)| RECT { left: bounds.left(), top: bounds.top(), right: bounds.right(), bottom: bounds.bottom() })
        .collect()
}

/// The display the cursor sits on, in the physical pixels the capture APIs use.
///
/// `cursor_position` and `window_rect` stay in AppKit points for hit testing; the
/// screenshot pipeline (freeze, overlay placement) works in physical pixels, so the
/// conversion goes through `coords` here instead.
pub(crate) fn cursor_monitor_rect() -> Option<RECT> {
    let cursor = ffi::cursor_location()?;
    let (_, bounds) = ffi::display_for_point(cursor.x, cursor.y)?;
    Some(super::coords::rect_to_host(bounds))
}

/// The cursor's position in physical screen pixels (screenshot payloads only).
pub(crate) fn cursor_position_host() -> Option<POINT> {
    let point = ffi::cursor_location()?;
    let (x, y) = super::coords::point_to_host(point);
    Some(POINT { x, y })
}
