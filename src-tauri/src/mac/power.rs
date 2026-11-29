//! Whether the console is quiet: the display is asleep or the screen is locked.
//!
//! The clipboard watch, the notification database and the full-screen check all run on timers.
//! While the user is away there is nothing for them to find, and waking the machine up for them
//! is what a background app must not do; they ask here instead. The answer is cached for a
//! second — several threads ask several times a second, and it only changes when the user locks
//! or unlocks the screen and when the display sleeps or wakes.

use std::{
    ffi::c_void,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use objc2::runtime::AnyObject;

use super::objc;

/// How long one answer is reused.
const CACHE: Duration = Duration::from_secs(1);

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    /// A +1 dictionary describing the current login session; released by the caller.
    fn CGSessionCopyCurrentDictionary() -> *mut c_void;
    /// Whether the display went to sleep.
    fn CGDisplayIsAsleep(display: u32) -> i32;
    /// The main display, which is the one the island lives on.
    fn CGMainDisplayID() -> u32;
    fn CFRelease(value: *const c_void);
}

/// Whether the screen is locked or the display is asleep: the periodic readers can rest.
pub(crate) fn console_quiet() -> bool {
    static CACHED: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut cached = CACHED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, quiet)) = *cached {
        if at.elapsed() < CACHE {
            return quiet;
        }
    }
    let quiet = read();
    *cached = Some((Instant::now(), quiet));
    quiet
}

fn read() -> bool {
    // SAFETY: both calls take no arguments the caller owns.
    let asleep = unsafe { CGDisplayIsAsleep(CGMainDisplayID()) } != 0;
    asleep || locked()
}

/// Whether the login session is locked. The dictionary is toll-free bridged to `NSDictionary`,
/// so its own lookups are the reads it expects.
fn locked() -> bool {
    // SAFETY: a plain copy of the session dictionary; the caller releases the +1 reference.
    let session = unsafe { CGSessionCopyCurrentDictionary() };
    if session.is_null() {
        return false;
    }
    // SAFETY: the objects read out of the dictionary stay alive while it does, and a selector
    // AppKit renamed answers empty through `guarded` instead of ending the process.
    let locked = objc::guarded(|| unsafe {
            let dictionary = session.cast::<AnyObject>();
            let key = objc::nsstring("CGSSessionScreenIsLocked")?;
            let value: *mut AnyObject = objc2::msg_send![dictionary, objectForKey: key];
            if value.is_null() {
                return Some(false);
            }
            let locked: bool = objc2::msg_send![value, boolValue];
            Some(locked)
        })
        .flatten()
        .unwrap_or(false);
    // SAFETY: the dictionary came from the +1 copy above and is not used afterwards.
    unsafe { CFRelease(session) };
    locked
}
