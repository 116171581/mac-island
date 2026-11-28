//! Which applications the system itself offers for `http` links.
//!
//! Launch Services keeps the list, so asking it beats guessing from a folder name:
//! `LSCopyAllHandlersForURLScheme` returns the bundle identifiers and
//! `LSCopyApplicationURLsForBundleIdentifier` the bundles, whose executable URL the
//! window list then has to match.

use super::{ffi, objc};

type CFBundleRef = *const core::ffi::c_void;
type CFURLRef = *const core::ffi::c_void;

/// `kCFURLPOSIXPathStyle`.
const POSIX_PATH_STYLE: isize = 0;

#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    fn LSCopyAllHandlersForURLScheme(scheme: CFStringRefLoose) -> *const core::ffi::c_void;
    fn LSCopyApplicationURLsForBundleIdentifier(
        bundle_identifier: CFStringRefLoose,
        error: *mut CFTypeRefLoose,
    ) -> *const core::ffi::c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFBundleCreate(allocator: CFTypeRefLoose, bundle_url: CFURLRef) -> CFBundleRef;
    fn CFBundleCopyExecutableURL(bundle: CFBundleRef) -> CFURLRef;
    fn CFURLCopyFileSystemPath(url: CFURLRef, style: isize) -> CFTypeRefLoose;
}

type CFStringRefLoose = *const core::ffi::c_void;
type CFTypeRefLoose = *const core::ffi::c_void;

/// Executable paths of every application the system uses for web links.
pub(crate) fn registered_browser_executables() -> Vec<String> {
    let mut paths = Vec::new();
    let Some(scheme) = ffi::cf_string("http") else {
        return paths;
    };
    // SAFETY: the scheme string is a live CFString; the returned array is owned here.
    let handlers = unsafe { LSCopyAllHandlersForURLScheme(scheme) };
    // SAFETY: the string was created above and is released once.
    unsafe { ffi::CFRelease(scheme) };
    if handlers.is_null() {
        return paths;
    }
    // SAFETY: `handlers` is a live CFArray of CFStrings.
    let count = unsafe { ffi::CFArrayGetCount(handlers) };
    for index in 0..count {
        // SAFETY: every index below `count` is valid in the array.
        let handler = unsafe { ffi::CFArrayGetValueAtIndex(handlers, index) };
        if handler.is_null() {
            continue;
        }
        let mut error: CFTypeRefLoose = std::ptr::null();
        // SAFETY: the identifier is a live CFString and the out pointer is a live local.
        let urls = unsafe { LSCopyApplicationURLsForBundleIdentifier(handler, &mut error) };
        if urls.is_null() {
            continue;
        }
        // SAFETY: `urls` is a live CFArray of CFURLs.
        if unsafe { ffi::CFArrayGetCount(urls) } > 0 {
            // SAFETY: the array has at least one entry.
            let url = unsafe { ffi::CFArrayGetValueAtIndex(urls, 0) };
            if let Some(path) = executable_of_bundle(url) {
                paths.push(path);
            }
        }
        // SAFETY: the array was created above and is released once.
        unsafe { ffi::CFRelease(urls) };
    }
    // SAFETY: the array was created above and is released once.
    unsafe { ffi::CFRelease(handlers) };
    paths
}

/// The `Contents/MacOS/...` executable inside the bundle `bundle_url` names.
fn executable_of_bundle(bundle_url: CFURLRef) -> Option<String> {
    // SAFETY: the URL is live and the allocator argument is the default one.
    let bundle = unsafe { CFBundleCreate(std::ptr::null(), bundle_url) };
    if bundle.is_null() {
        return None;
    }
    // SAFETY: the bundle is live; the executable URL, when present, is owned here.
    let executable = unsafe { CFBundleCopyExecutableURL(bundle) };
    let text = if executable.is_null() {
        None
    } else {
        // SAFETY: the URL is live and the style is a plain enum value.
        let path = unsafe { CFURLCopyFileSystemPath(executable, POSIX_PATH_STYLE) };
        let text = objc::string_from_void(path.cast_mut());
        if !path.is_null() {
            // SAFETY: the path string was created above and is released once.
            unsafe { ffi::CFRelease(path) };
        }
        // SAFETY: the URL was created above and is released once.
        unsafe { ffi::CFRelease(executable) };
        text
    };
    // SAFETY: the bundle was created above and is released once.
    unsafe { ffi::CFRelease(bundle) };
    text
}
