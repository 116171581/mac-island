//! Clipboard monitoring.
//!
//! macOS has no clipboard-change notification, so a polling thread watches the
//! pasteboard's change count and posts the same `WM_CLIPBOARDUPDATE` the Windows
//! build receives from the system.

use std::{
    collections::HashSet,
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

use super::{
    message_window, power,
    objc,
    types::{HWND, WM_CLIPBOARDUPDATE},
};

/// How often the pasteboard's change count is read while nothing has changed lately. macOS has no
/// clipboard notification at all, so this poll is the only sign a copy happened, and a second is
/// as long as a copy may take to reach the history.
const POLL: Duration = Duration::from_millis(1000);
/// How often it is read just after a change: a burst of copies — a list, several files — reaches
/// the history without a second's wait each.
const BURST: Duration = Duration::from_millis(250);
/// How long the burst lasts after the last change seen.
const BURST_FOR: Duration = Duration::from_secs(3);
/// How often the loop wakes while the console is quiet. Nothing is copied with the screen locked
/// or the display asleep, and the check that says so is cached (see [`power::console_quiet`]).
const QUIET_POLL: Duration = Duration::from_secs(2);

/// How long to wait before looking at the pasteboard again.
fn interval(burst_until: Option<Instant>) -> Duration {
    if power::console_quiet() {
        return QUIET_POLL;
    }
    if burst_until.is_some_and(|until| until > Instant::now()) {
        BURST
    } else {
        POLL
    }
}

fn listeners() -> &'static Mutex<HashSet<u32>> {
    static LISTENERS: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();
    LISTENERS.get_or_init(Mutex::default)
}

fn pasteboard_change_count() -> Option<isize> {
    let class = objc::class("NSPasteboard")?;
    // SAFETY: `generalPasteboard` returns the live system pasteboard.
    let board: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![class, generalPasteboard] };
    if board.is_null() {
        return None;
    }
    // SAFETY: a plain counter read on the live pasteboard.
    Some(unsafe { objc2::msg_send![board, changeCount] })
}

/// Starts delivering clipboard changes to `window`.
pub(crate) fn add_format_listener(window: HWND) -> Result<(), String> {
    let number = window.number().ok_or_else(|| "the window handle is empty".to_string())?;
    listeners()
        .lock()
        .map_err(|_| "the clipboard listener table is poisoned".to_string())?
        .insert(number);
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let _ = thread::Builder::new().name("clipboard-watch".into()).spawn(|| {
            let _pool = objc::AutoreleasePool::new();
            let mut last = pasteboard_change_count();
            let mut burst_until = None;
            loop {
                thread::sleep(interval(burst_until));
                if power::console_quiet() {
                    continue;
                }
                let Some(count) = pasteboard_change_count() else {
                    continue;
                };
                if last == Some(count) {
                    continue;
                }
                last = Some(count);
                burst_until = Some(Instant::now() + BURST_FOR);
                let windows: Vec<HWND> = listeners()
                    .lock()
                    .map(|set| set.iter().map(|number| HWND::from_number(*number)).collect())
                    .unwrap_or_default();
                for window in windows {
                    let _ = message_window::post_message(window, WM_CLIPBOARDUPDATE);
                }
            }
        });
    });
    Ok(())
}

/// Stops delivering clipboard changes to `window`.
pub(crate) fn remove_format_listener(window: HWND) -> Result<(), String> {
    let Some(number) = window.number() else {
        return Ok(());
    };
    listeners()
        .lock()
        .map_err(|_| "the clipboard listener table is poisoned".to_string())?
        .remove(&number);
    Ok(())
}

/// Replaces the pasteboard with a file list, the macOS equivalent of `CF_HDROP`.
pub(crate) fn set_file_list(paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let _pool = objc::AutoreleasePool::new();
    let Some(pasteboard) = objc::class("NSPasteboard") else {
        return Err("NSPasteboard is unavailable".to_string());
    };
    let Some(url_class) = objc::class("NSURL") else {
        return Err("NSURL is unavailable".to_string());
    };
    let Some(array_class) = objc::class("NSMutableArray") else {
        return Err("NSMutableArray is unavailable".to_string());
    };
    // SAFETY: `array` returns a fresh mutable array owned by this autorelease pool.
    let array: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![array_class, array] };
    if array.is_null() {
        return Err("could not create the pasteboard array".to_string());
    }
    for path in paths {
        let Some(text) = super::ffi::cf_string(path) else {
            continue;
        };
        // SAFETY: `text` is a live CFString (bridged to NSString) and the class method
        // returns an autoreleased NSURL.
        let url: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![url_class, fileURLWithPath: text] };
        // SAFETY: the string is no longer needed once the URL copied it.
        unsafe { super::ffi::CFRelease(text) };
        if url.is_null() {
            continue;
        }
        // SAFETY: `array` is a live mutable array; the URL is retained by it.
        let _: () = unsafe { objc2::msg_send![array, addObject: url] };
    }
    // SAFETY: `generalPasteboard` returns the live system pasteboard.
    let board: *mut objc2::runtime::AnyObject = unsafe { objc2::msg_send![pasteboard, generalPasteboard] };
    if board.is_null() {
        return Err("the system pasteboard is unavailable".to_string());
    }
    // SAFETY: plain calls on the live pasteboard; `writeObjects:` retains what it keeps.
    let written: bool = unsafe {
        let _: isize = objc2::msg_send![board, clearContents];
        objc2::msg_send![board, writeObjects: array]
    };
    if written {
        Ok(())
    } else {
        Err("the system pasteboard refused the file list".to_string())
    }
}
