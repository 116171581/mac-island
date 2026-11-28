//! The few Objective-C calls the macOS layer makes, kept in one place so the
//! `unsafe` and the selector names stay together.

use std::ffi::CStr;

use objc2::runtime::{AnyClass, AnyObject};

extern "C" {
    fn objc_autoreleasePoolPush() -> *mut core::ffi::c_void;
    fn objc_autoreleasePoolPop(pool: *mut core::ffi::c_void);
    /// The one queue every AppKit call has to run on. `dispatch_get_main_queue()` is a C macro
    /// over this global, so the name here is the queue object itself, never read.
    static _dispatch_main_q: core::ffi::c_void;
    fn dispatch_async_f(
        queue: *mut core::ffi::c_void,
        context: *mut core::ffi::c_void,
        work: unsafe extern "C" fn(*mut core::ffi::c_void),
    );
    /// Non-zero on the main thread; a plain query, unlike AppKit's own.
    fn pthread_main_np() -> core::ffi::c_int;
}

/// Runs AppKit work on the main thread: right away when the caller is already there, on the
/// main queue otherwise.
///
/// AppKit traps a window change made from another thread ("Must only be used from the main
/// thread", macOS 27), and the island's own threads are exactly where those calls come from:
/// the cursor loop runs at 83 Hz beside the main event loop, and the monitor-following loop
/// moves the window from its own too.
pub(crate) fn on_main_thread<F: FnOnce() + Send + 'static>(work: F) {
    if is_main_thread() {
        work();
        return;
    }
    let work: Box<dyn FnOnce() + Send> = Box::new(work);
    let context = Box::into_raw(Box::new(work)).cast::<core::ffi::c_void>();
    let queue = std::ptr::addr_of!(_dispatch_main_q).cast_mut();
    // SAFETY: `context` is a Box the trampoline takes back exactly once, on the main queue.
    unsafe { dispatch_async_f(queue, context, trampoline) };
}

/// Runs and drops the boxed closure `on_main_thread` handed over.
///
/// SAFETY: `context` came from `on_main_thread` and reaches the queue exactly once.
unsafe extern "C" fn trampoline(context: *mut core::ffi::c_void) {
    // SAFETY: as above; the box frees itself right after the call.
    let work = unsafe { Box::from_raw(context.cast::<Box<dyn FnOnce() + Send>>()) };
    work();
}

/// Whether the calling thread is the main one.
fn is_main_thread() -> bool {
    // SAFETY: a plain query about the current thread.
    unsafe { pthread_main_np() != 0 }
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

/// Whether a class answers a selector. A class method that is not there throws inside
/// `msg_send!`, which ends the process: asking first keeps a renamed AppKit API a no-op.
pub(crate) fn class_responds(class: &AnyClass, selector: &str) -> bool {
    let Ok(name) = std::ffi::CString::new(selector) else {
        return false;
    };
    class.class_method(objc2::runtime::Sel::register(&name)).is_some()
}

/// Runs an Objective-C call, turning an exception into `None` instead of ending the process.
///
/// AppKit answers a selector a class does not have with `NSInvalidArgumentException`, and a
/// foreign exception unwinding into Rust aborts the whole app: a misnamed selector once took
/// the island down the moment it read the now-playing app. The calls this tree hand-writes
/// selectors for go through here, so the same mistake costs one empty read instead.
pub(crate) fn guarded<T>(call: impl FnOnce() -> T) -> Option<T> {
    objc2::exception::catch(std::panic::AssertUnwindSafe(call)).ok()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selector_that_is_not_there_answers_empty_instead_of_aborting() {
        let class = class("NSObject").expect("NSObject is always loaded");
        let sent = guarded(|| {
            // SAFETY: `guarded` is what contains the exception this selector raises, which is
            // the point of the test: without it the process ends here.
            let _: *mut AnyObject = unsafe { objc2::msg_send![class, thisSelectorDoesNotExist] };
        });
        assert!(sent.is_none());
    }
}
