//! The few Objective-C calls the macOS layer makes, kept in one place so the
//! `unsafe` and the selector names stay together.

use std::ffi::CStr;

use objc2::runtime::{AnyClass, AnyObject};

extern "C" {
    fn objc_autoreleasePoolPush() -> *mut core::ffi::c_void;
    fn objc_autoreleasePoolPop(pool: *mut core::ffi::c_void);
}

/// An Objective-C autorelease pool, for the threads that create framework objects.
pub(crate) struct AutoreleasePool(*mut core::ffi::c_void);

impl AutoreleasePool {
    pub(crate) fn new() -> Self {
        // SAFETY: a plain push of an empty pool on this thread.
        Self(unsafe { objc_autoreleasePoolPush() })
    }
}

impl Drop for AutoreleasePool {
    fn drop(&mut self) {
        // SAFETY: the token came from the matching push on this thread.
        unsafe { objc_autoreleasePoolPop(self.0) };
    }
}

/// Looks a class up by name; `None` when the framework holding it is not loaded.
pub(crate) fn class(name: &str) -> Option<&'static AnyClass> {
    let name = std::ffi::CString::new(name).ok()?;
    AnyClass::get(&name)
}

/// Reads an `NSString` as a Rust string. `None` for nil or non-UTF-8 text.
pub(crate) fn string_from(value: *mut AnyObject) -> Option<String> {
    if value.is_null() {
        return None;
    }
    // SAFETY: `value` is an NSString (or nil, checked above); UTF8String returns a
    // NUL-terminated C string owned by the string.
    let pointer: *const core::ffi::c_char = unsafe { objc2::msg_send![value, UTF8String] };
    if pointer.is_null() {
        return None;
    }
    // SAFETY: the pointer is NUL-terminated and stays alive while `value` is borrowed.
    Some(unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned())
}

/// Reads an `NSString` out of a pointer typed as `*mut c_void`.
pub(crate) fn string_from_void(value: *mut core::ffi::c_void) -> Option<String> {
    string_from(value.cast::<AnyObject>())
}

/// An autoreleased `NSString` holding `text`; `None` for text with an interior NUL or
/// when Foundation is missing.
pub(crate) fn nsstring(text: &str) -> Option<*mut AnyObject> {
    let text = std::ffi::CString::new(text).ok()?;
    let class = class("NSString")?;
    // SAFETY: the argument is a NUL-terminated UTF-8 string that outlives the call, and
    // `stringWithUTF8String:` returns an object owned by the ambient autorelease pool.
    let value: *mut AnyObject = unsafe { objc2::msg_send![class, stringWithUTF8String: text.as_ptr()] };
    if value.is_null() {
        None
    } else {
        Some(value)
    }
}
