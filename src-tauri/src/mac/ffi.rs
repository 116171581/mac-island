//! Raw Core Graphics / Core Foundation / Carbon calls, wrapped just enough that the
//! rest of the macOS layer never writes `unsafe`.
//!
//! The bindings are hand-written on purpose: the crate needs a handful of stable C
//! entry points, and spelling them out keeps the platform layer free of a large
//! binding dependency that would need to track every macOS release.

use std::ffi::{CStr, CString};

pub(crate) type CFTypeRef = *const core::ffi::c_void;
pub(crate) type CFArrayRef = *const core::ffi::c_void;
pub(crate) type CFDictionaryRef = *const core::ffi::c_void;
pub(crate) type CFStringRef = *const core::ffi::c_void;
pub(crate) type CFNumberRef = *const core::ffi::c_void;
pub(crate) type CFDataRef = *const core::ffi::c_void;
pub(crate) type CGImageRef = *mut core::ffi::c_void;
pub(crate) type CGContextRef = *mut core::ffi::c_void;
pub(crate) type CGColorSpaceRef = *mut core::ffi::c_void;
pub(crate) type CGEventRef = *mut core::ffi::c_void;
pub(crate) type CGEventSourceRef = *mut core::ffi::c_void;
pub(crate) type CGDisplayStreamRef = *mut core::ffi::c_void;
pub(crate) type CGDisplayModeRef = *mut core::ffi::c_void;

pub(crate) type CGDirectDisplayID = u32;
pub(crate) type CGWindowID = u32;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CGPoint {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CGSize {
    pub(crate) width: f64,
    pub(crate) height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CGRect {
    pub(crate) origin: CGPoint,
    pub(crate) size: CGSize,
}

impl CGRect {
    pub(crate) fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { origin: CGPoint { x, y }, size: CGSize { width, height } }
    }

    pub(crate) fn left(&self) -> i32 {
        self.origin.x.round() as i32
    }

    pub(crate) fn top(&self) -> i32 {
        self.origin.y.round() as i32
    }

    pub(crate) fn right(&self) -> i32 {
        (self.origin.x + self.size.width).round() as i32
    }

    pub(crate) fn bottom(&self) -> i32 {
        (self.origin.y + self.size.height).round() as i32
    }
}

// SAFETY: on 64-bit macOS `NSRect` is `CGRect`, a `{CGPoint=dd}{CGSize=dd}` structure; the
// encoding says exactly that, which is all `msg_send!` needs to pass or return one.
unsafe impl objc2::Encode for CGPoint {
    const ENCODING: objc2::encode::Encoding =
        objc2::encode::Encoding::Struct("CGPoint", &[objc2::encode::Encoding::Double, objc2::encode::Encoding::Double]);
}

// SAFETY: `NSPoint` is `CGPoint`, so the two doubles above are its whole layout.
unsafe impl objc2::Encode for CGRect {
    const ENCODING: objc2::encode::Encoding = objc2::encode::Encoding::Struct(
        "CGRect",
        &[
            objc2::encode::Encoding::Struct("CGPoint", &[objc2::encode::Encoding::Double, objc2::encode::Encoding::Double]),
            objc2::encode::Encoding::Struct("CGSize", &[objc2::encode::Encoding::Double, objc2::encode::Encoding::Double]),
        ],
    );
}

// SAFETY: a pointer to that struct is encoded as a pointer to it, which is what
// `CGImageForProposedRect:` and friends take.
unsafe impl objc2::RefEncode for CGRect {
    const ENCODING_REF: objc2::encode::Encoding =
        objc2::encode::Encoding::Pointer(&<Self as objc2::Encode>::ENCODING);
}

/// `kCGWindowListOptionOnScreenOnly`.
pub(crate) const LIST_ON_SCREEN_ONLY: u32 = 1 << 0;
/// `kCGWindowListOptionOnScreenBelowWindow`: everything on screen behind one window.
pub(crate) const LIST_ON_SCREEN_BELOW_WINDOW: u32 = 1 << 2;
/// `kCGWindowListOptionIncludingWindow`.
pub(crate) const LIST_INCLUDING_WINDOW: u32 = 1 << 3;
/// `kCGWindowListExcludeDesktopElements`.
pub(crate) const LIST_EXCLUDE_DESKTOP_ELEMENTS: u32 = 1 << 4;
/// `kCGNullWindowID`.
pub(crate) const NULL_WINDOW_ID: CGWindowID = 0;
/// `kCGWindowImageDefault`.
pub(crate) const IMAGE_DEFAULT: u32 = 0;
/// `kCGWindowImageBoundsIgnoreFraming`.
pub(crate) const IMAGE_BOUNDS_IGNORE_FRAMING: u32 = 1 << 0;
/// `kCGWindowImageBestResolution`.
pub(crate) const IMAGE_BEST_RESOLUTION: u32 = 1 << 3;
/// `kCGWindowImageNominalResolution`: one pixel per point, never the display's own scale.
/// A capture at the display's scale costs four times the pixels for a picture the glass
/// throws away immediately (it reads back a quarter of the physical pixels).
pub(crate) const IMAGE_NOMINAL_RESOLUTION: u32 = 1 << 4;

/// `kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst`: BGRA rows.
pub(crate) const BITMAP_BGRA: u32 = 2 | (2 << 12);

/// `kCGEventSourceStateCombinedSessionState`.
pub(crate) const EVENT_SOURCE_COMBINED: i32 = 0;
/// `kCGHIDEventTap`: events posted here are delivered like real hardware input.
pub(crate) const HID_EVENT_TAP: u32 = 0;
/// `kCGSessionEventTap`.
pub(crate) const SESSION_EVENT_TAP: u32 = 1;

/// `kCGMouseEventLeftMouseDown`.
pub(crate) const MOUSE_EVENT_LEFT_DOWN: u32 = 1;
pub(crate) const MOUSE_EVENT_LEFT_UP: u32 = 2;
pub(crate) const MOUSE_EVENT_RIGHT_DOWN: u32 = 3;
pub(crate) const MOUSE_EVENT_RIGHT_UP: u32 = 4;
pub(crate) const MOUSE_EVENT_OTHER_DOWN: u32 = 25;
pub(crate) const MOUSE_EVENT_OTHER_UP: u32 = 26;
pub(crate) const MOUSE_BUTTON_LEFT: u32 = 0;

/// `kCGEventFlagMaskShift` / `Control` / `Alternate` / `Command`.
pub(crate) const FLAG_SHIFT: u64 = 1 << 17;
pub(crate) const FLAG_CONTROL: u64 = 1 << 18;
pub(crate) const FLAG_ALTERNATE: u64 = 1 << 19;
pub(crate) const FLAG_COMMAND: u64 = 1 << 20;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    pub(crate) fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: CGWindowID) -> CFArrayRef;
    pub(crate) fn CGWindowListCreateImage(
        screen_bounds: CGRect,
        list_option: u32,
        window_id: CGWindowID,
        image_option: u32,
    ) -> CGImageRef;
    pub(crate) fn CGWindowListCreateDescriptionFromArray(window_array: CFArrayRef) -> CFArrayRef;
    pub(crate) fn CGRectMakeWithDictionaryRepresentation(dict: CFDictionaryRef, rect: *mut CGRect) -> bool;

    pub(crate) fn CGMainDisplayID() -> CGDirectDisplayID;
    pub(crate) fn CGDisplayBounds(display: CGDirectDisplayID) -> CGRect;
    pub(crate) fn CGDisplayPixelsWide(display: CGDirectDisplayID) -> usize;
    pub(crate) fn CGDisplayPixelsHigh(display: CGDirectDisplayID) -> usize;
    /// The display's current mode, retained: release it with `CFRelease`.
    pub(crate) fn CGDisplayCopyDisplayMode(display: CGDirectDisplayID) -> CGDisplayModeRef;
    /// The mode's size in points, and the backing size it is scaled from.
    pub(crate) fn CGDisplayModeGetWidth(mode: CGDisplayModeRef) -> usize;
    pub(crate) fn CGDisplayModeGetPixelWidth(mode: CGDisplayModeRef) -> usize;
    pub(crate) fn CGGetDisplaysWithRect(rect: CGRect, max_displays: u32, displays: *mut CGDirectDisplayID, matching: *mut u32) -> i32;
    pub(crate) fn CGGetActiveDisplayList(max_displays: u32, displays: *mut CGDirectDisplayID, count: *mut u32) -> i32;
    pub(crate) fn CGPreflightScreenCaptureAccess() -> bool;
    pub(crate) fn CGRequestScreenCaptureAccess() -> bool;

    pub(crate) fn CGEventCreate(source: CGEventSourceRef) -> CGEventRef;
    pub(crate) fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
    pub(crate) fn CGEventCreateMouseEvent(
        source: CGEventSourceRef,
        mouse_type: u32,
        location: CGPoint,
        button: u32,
    ) -> CGEventRef;
    pub(crate) fn CGEventCreateKeyboardEvent(source: CGEventSourceRef, keycode: u16, key_down: bool) -> CGEventRef;
    pub(crate) fn CGEventCreateScrollWheelEvent(source: CGEventSourceRef, units: u32, wheel_count: u32, ...) -> CGEventRef;
    pub(crate) fn CGEventPost(tap: u32, event: CGEventRef);
    pub(crate) fn CGEventSourceCreate(state: i32) -> CGEventSourceRef;
    pub(crate) fn CGEventSourceFlagsState(state: i32) -> u64;
    pub(crate) fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;

    pub(crate) fn CGImageGetWidth(image: CGImageRef) -> usize;
    pub(crate) fn CGImageGetHeight(image: CGImageRef) -> usize;
    pub(crate) fn CGImageRelease(image: CGImageRef);
    pub(crate) fn CGColorSpaceCreateDeviceRGB() -> CGColorSpaceRef;
    pub(crate) fn CGColorSpaceRelease(space: CGColorSpaceRef);
    pub(crate) fn CGBitmapContextCreate(
        data: *mut core::ffi::c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: CGColorSpaceRef,
        bitmap_info: u32,
    ) -> CGContextRef;
    pub(crate) fn CGBitmapContextCreateImage(context: CGContextRef) -> CGImageRef;
    pub(crate) fn CGContextDrawImage(context: CGContextRef, rect: CGRect, image: CGImageRef);
    pub(crate) fn CGContextRelease(context: CGContextRef);
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    pub(crate) fn CFArrayGetCount(array: CFArrayRef) -> isize;
    pub(crate) fn CFArrayGetValueAtIndex(array: CFArrayRef, idx: isize) -> CFTypeRef;
    pub(crate) fn CFArrayCreate(
        allocator: CFTypeRef,
        values: *const CFTypeRef,
        num_values: isize,
        callbacks: *const core::ffi::c_void,
    ) -> CFArrayRef;
    pub(crate) fn CFNumberCreate(allocator: CFTypeRef, number_type: i64, value_ptr: *const core::ffi::c_void) -> CFNumberRef;
    pub(crate) fn CFDictionaryGetValue(dict: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
    pub(crate) fn CFDictionaryCreate(
        allocator: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        num_values: isize,
        key_callbacks: *const core::ffi::c_void,
        value_callbacks: *const core::ffi::c_void,
    ) -> CFDictionaryRef;
    pub(crate) fn CFNumberGetValue(number: CFNumberRef, the_type: i64, value_ptr: *mut core::ffi::c_void) -> bool;
    pub(crate) fn CFBooleanGetValue(boolean: CFTypeRef) -> bool;
    pub(crate) fn CFStringGetCString(string: CFStringRef, buffer: *mut u8, buffer_size: isize, encoding: u32) -> bool;
    pub(crate) fn CFStringGetLength(string: CFStringRef) -> isize;
    pub(crate) fn CFStringCreateMutableCopy(alloc: CFTypeRef, capacity: isize, string: CFStringRef) -> CFTypeRef;
    pub(crate) fn CFStringTransform(string: CFTypeRef, range: *mut core::ffi::c_void, transform: CFTypeRef, reverse: u8) -> bool;
    pub(crate) fn CFStringCreateWithBytes(
        alloc: CFTypeRef,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external_representation: bool,
    ) -> CFStringRef;
    pub(crate) fn CFDataGetBytePtr(data: CFDataRef) -> *const u8;
    pub(crate) fn CFDataGetLength(data: CFDataRef) -> isize;
    pub(crate) fn CFDataGetTypeID() -> usize;
    pub(crate) fn CFGetTypeID(cf: CFTypeRef) -> usize;
    pub(crate) fn CFStringGetTypeID() -> usize;
    pub(crate) fn CFNumberGetTypeID() -> usize;
    pub(crate) fn CFBooleanGetTypeID() -> usize;
    pub(crate) fn CFDictionaryGetTypeID() -> usize;
    pub(crate) fn CFArrayGetTypeID() -> usize;
    pub(crate) fn CFRelease(cf: CFTypeRef);

    pub(crate) static kCGWindowNumber: CFStringRef;
    pub(crate) static kCGWindowOwnerPID: CFStringRef;
    pub(crate) static kCGWindowBounds: CFStringRef;
    pub(crate) static kCGWindowLayer: CFStringRef;
    pub(crate) static kCGWindowName: CFStringRef;
    pub(crate) static kCGWindowIsOnscreen: CFStringRef;

    pub(crate) static kCFTypeArrayCallBacks: core::ffi::c_void;
    pub(crate) static kCFTypeDictionaryKeyCallBacks: core::ffi::c_void;
    pub(crate) static kCFTypeDictionaryValueCallBacks: core::ffi::c_void;
    pub(crate) static kCFBooleanTrue: CFTypeRef;
}

// The Accessibility switch the media keys and the hotkeys need.
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
}

/// Whether this app may synthesize input for the user. Media keys (the island's music
/// buttons) and the global shortcuts are dropped by the system when it answers `false`.
pub(crate) fn is_process_trusted() -> bool {
    // SAFETY: a plain query about this process's own trust.
    unsafe { AXIsProcessTrusted() }
}

/// Asks the system for that switch, which shows its own prompt and puts the app in the
/// Accessibility list of System Settings. Answers whether the app is trusted right now.
pub(crate) fn request_process_trust() -> bool {
    // SAFETY: the dictionary is built for this call out of the framework's own constant key
    // and value, is read by the framework, and is released right after.
    unsafe {
        let keys = [kAXTrustedCheckOptionPrompt];
        let values = [kCFBooleanTrue];
        let options = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            1,
            (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
            (&raw const kCFTypeDictionaryValueCallBacks).cast(),
        );
        let trusted = AXIsProcessTrustedWithOptions(options);
        if !options.is_null() {
            CFRelease(options);
        }
        trusted
    }
}

/// `kCFNumberIntType`.
const NUMBER_INT: i64 = 9;
/// `kCFNumberSInt64Type`.
const NUMBER_SINT64: i64 = 4;
/// `kCFStringEncodingUTF8`.
const ENCODING_UTF8: u32 = 0x0800_0100;
/// `kCFNumberDoubleType`.
const NUMBER_DOUBLE: i64 = 13;
/// `kCFNumberSInt32Type`.
const NUMBER_SINT32: i64 = 3;

pub(crate) struct CFArrayGuard(pub(crate) CFArrayRef);

impl Drop for CFArrayGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the pointer came from a Core Foundation "copy" call and is owned here.
            unsafe { CFRelease(self.0) };
        }
    }
}

pub(crate) struct CGImageGuard(pub(crate) CGImageRef);

impl Drop for CGImageGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the image came from a Core Graphics "create"/"copy" call and is owned here.
            unsafe { CGImageRelease(self.0) };
        }
    }
}

/// Reads an integer out of a window-list dictionary.
pub(crate) fn dict_int(dict: CFDictionaryRef, key: CFStringRef) -> Option<i64> {
    // SAFETY: `dict` is a live dictionary from the window list and `key` a static string.
    let value = unsafe { CFDictionaryGetValue(dict, key) };
    if value.is_null() {
        return None;
    }
    // SAFETY: type ids are plain function calls and `value` is a live Core Foundation object.
    let is_number = unsafe { CFGetTypeID(value) == CFNumberGetTypeID() };
    if !is_number {
        return None;
    }
    let mut out: i64 = 0;
    // SAFETY: `value` is a CFNumber and the out pointer is a live local of the matching type.
    let ok = unsafe { CFNumberGetValue(value, NUMBER_SINT64, (&raw mut out).cast()) };
    ok.then_some(out)
}

/// Reads a boolean out of a window-list dictionary.
pub(crate) fn dict_bool(dict: CFDictionaryRef, key: CFStringRef) -> Option<bool> {
    // SAFETY: `dict` is a live dictionary and `key` a static string.
    let value = unsafe { CFDictionaryGetValue(dict, key) };
    if value.is_null() {
        return None;
    }
    // SAFETY: plain type-id call on a live object.
    let is_boolean = unsafe { CFGetTypeID(value) == CFBooleanGetTypeID() };
    if !is_boolean {
        return None;
    }
    // SAFETY: `value` is a CFBoolean.
    Some(unsafe { CFBooleanGetValue(value) })
}

/// Reads a rectangle out of a window-list dictionary.
pub(crate) fn dict_rect(dict: CFDictionaryRef, key: CFStringRef) -> Option<CGRect> {
    // SAFETY: `dict` is a live dictionary and `key` a static string.
    let value = unsafe { CFDictionaryGetValue(dict, key) };
    if value.is_null() {
        return None;
    }
    // SAFETY: plain type-id call on a live object.
    let is_dictionary = unsafe { CFGetTypeID(value) == CFDictionaryGetTypeID() };
    if !is_dictionary {
        return None;
    }
    let mut rect = CGRect::default();
    // SAFETY: `value` is a dictionary and the out pointer is a live local.
    let ok = unsafe { CGRectMakeWithDictionaryRepresentation(value, &mut rect) };
    ok.then_some(rect)
}

/// Reads a 32-bit integer out of a dictionary.
pub(crate) fn dict_int32(dict: CFDictionaryRef, key: CFStringRef) -> Option<i32> {
    // SAFETY: `dict` is a live dictionary and `key` a live Core Foundation string.
    let value = unsafe { CFDictionaryGetValue(dict, key) };
    if value.is_null() {
        return None;
    }
    // SAFETY: plain type-id call on a live object.
    let is_number = unsafe { CFGetTypeID(value) == CFNumberGetTypeID() };
    if !is_number {
        return None;
    }
    let mut out: i32 = 0;
    // SAFETY: `value` is a CFNumber and the out pointer is a live local of the matching type.
    let ok = unsafe { CFNumberGetValue(value, NUMBER_SINT32, (&raw mut out).cast()) };
    ok.then_some(out)
}

/// Reads a string out of a window-list dictionary.
pub(crate) fn dict_string(dict: CFDictionaryRef, key: CFStringRef) -> Option<String> {
    // SAFETY: `dict` is a live dictionary and `key` a static string.
    let value = unsafe { CFDictionaryGetValue(dict, key) };
    if value.is_null() {
        return None;
    }
    // SAFETY: plain type-id call on a live object.
    let is_string = unsafe { CFGetTypeID(value) == CFStringGetTypeID() };
    if !is_string {
        return None;
    }
    let mut buffer = [0u8; 512];
    // SAFETY: `value` is a CFString and the buffer is a live local sized for UTF-8 output.
    let ok = unsafe { CFStringGetCString(value, buffer.as_mut_ptr(), buffer.len() as isize, ENCODING_UTF8) };
    if !ok {
        return None;
    }
    // SAFETY: the call above wrote a NUL-terminated string into the buffer.
    let text = unsafe { CStr::from_ptr(buffer.as_ptr().cast()) };
    Some(text.to_string_lossy().into_owned())
}

/// Reads a double out of a dictionary.
pub(crate) fn dict_double(dict: CFDictionaryRef, key: CFStringRef) -> Option<f64> {
    // SAFETY: `dict` is a live dictionary and `key` a live Core Foundation string.
    let value = unsafe { CFDictionaryGetValue(dict, key) };
    if value.is_null() {
        return None;
    }
    // SAFETY: plain type-id call on a live object.
    let is_number = unsafe { CFGetTypeID(value) == CFNumberGetTypeID() };
    if !is_number {
        return None;
    }
    let mut out: f64 = 0.0;
    // SAFETY: `value` is a CFNumber and the out pointer is a live local of the matching type.
    let ok = unsafe { CFNumberGetValue(value, NUMBER_DOUBLE, (&raw mut out).cast()) };
    ok.then_some(out)
}

/// Reads the bytes of a data value in a dictionary (artwork, for instance).
pub(crate) fn dict_data(dict: CFDictionaryRef, key: CFStringRef) -> Option<Vec<u8>> {
    // SAFETY: `dict` is a live dictionary and `key` a live Core Foundation string.
    let value = unsafe { CFDictionaryGetValue(dict, key) };
    if value.is_null() {
        return None;
    }
    // SAFETY: plain type-id call on a live object.
    let is_data = unsafe { CFGetTypeID(value) == CFDataGetTypeID() };
    if !is_data {
        return None;
    }
    // SAFETY: `value` is a CFData; both calls read it without copying anything out.
    let (pointer, length) = unsafe { (CFDataGetBytePtr(value), CFDataGetLength(value)) };
    if pointer.is_null() || length <= 0 {
        return None;
    }
    // SAFETY: the data owns `length` readable bytes at `pointer`.
    Some(unsafe { std::slice::from_raw_parts(pointer, length as usize) }.to_vec())
}

/// Wraps a Rust string as a Core Foundation string (used for pasteboard-free lookups).
pub(crate) fn cf_string(text: &str) -> Option<CFStringRef> {
    let bytes = CString::new(text).ok()?;
    // SAFETY: the byte pointer is valid for the call, which copies the bytes.
    let string = unsafe { CFStringCreateWithBytes(std::ptr::null(), bytes.as_ptr().cast(), bytes.as_bytes().len() as isize, ENCODING_UTF8, false) };
    (!string.is_null()).then_some(string)
}

/// Owns a Core Foundation object handed over by a "create"/"copy" call.
pub(crate) struct CFStringGuard(pub(crate) CFStringRef);

impl Drop for CFStringGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the pointer came from a Core Foundation "create"/"copy" call and is owned here.
            unsafe { CFRelease(self.0) };
        }
    }
}

/// The text of a Core Foundation string.
pub(crate) fn cf_string_to_rust(string: CFStringRef) -> Option<String> {
    if string.is_null() {
        return None;
    }
    // SAFETY: a plain accessor on a live string.
    let length = usize::try_from(unsafe { CFStringGetLength(string) }).ok()?;
    // UTF-8 needs at most three bytes per UTF-16 unit, plus the terminator; surrogate pairs
    // only make the buffer longer than necessary.
    let capacity = length.saturating_mul(4).saturating_add(1);
    let mut buffer = vec![0u8; capacity];
    // SAFETY: `buffer` is writable for `capacity` bytes and the call is asked for UTF-8,
    // so it writes a NUL-terminated string that fits.
    let ok = unsafe { CFStringGetCString(string, buffer.as_mut_ptr(), capacity as isize, ENCODING_UTF8) };
    if !ok {
        return None;
    }
    let end = buffer.iter().position(|byte| *byte == 0)?;
    Some(String::from_utf8_lossy(&buffer[..end]).into_owned())
}

/// `text` rewritten by one of ICU's transforms (`Hant-Hans`, `Hans-Hant`, `Any-Latin`, …).
pub(crate) fn string_transform(text: &str, transform: &str) -> Option<String> {
    let source = CFStringGuard(cf_string(text)?);
    let identifier = CFStringGuard(cf_string(transform)?);
    // SAFETY: both strings are live; the copy is owned by this value.
    let mutable = CFStringGuard(unsafe { CFStringCreateMutableCopy(std::ptr::null(), 0, source.0) });
    if mutable.0.is_null() {
        return None;
    }
    // SAFETY: `mutable` is a live mutable string; a null range means "the whole string".
    let converted = unsafe { CFStringTransform(mutable.0, std::ptr::null_mut(), identifier.0, 0) };
    if !converted {
        return None;
    }
    cf_string_to_rust(mutable.0)
}

/// The current cursor position in screen coordinates (origin top left, y down).
pub(crate) fn cursor_location() -> Option<CGPoint> {
    // SAFETY: a null source asks for the current state; the event is released below.
    let event = unsafe { CGEventCreate(std::ptr::null_mut()) };
    if event.is_null() {
        return None;
    }
    // SAFETY: `event` is a live CGEvent.
    let point = unsafe { CGEventGetLocation(event) };
    // SAFETY: the event is owned here and no longer used.
    unsafe { CFRelease(event.cast_const()) };
    Some(point)
}

/// The display holding the given point, with its bounds in screen coordinates.
pub(crate) fn display_for_point(x: f64, y: f64) -> Option<(CGDirectDisplayID, CGRect)> {
    let mut display: CGDirectDisplayID = 0;
    let mut count: u32 = 0;
    // SAFETY: the out pointers are live locals with room for one display.
    let result = unsafe { CGGetDisplaysWithRect(CGRect::new(x, y, 1.0, 1.0), 1, &mut display, &mut count) };
    if result != 0 || count == 0 {
        return None;
    }
    // SAFETY: `display` was written by the call above.
    Some((display, unsafe { CGDisplayBounds(display) }))
}

/// The main display's height in points. AppKit measures y upwards from its bottom edge,
/// Core Graphics downwards from its top, and this height is what joins the two origins.
pub(crate) fn main_display_height() -> Option<f64> {
    // SAFETY: a plain display query; the main display always exists.
    let display = unsafe { CGMainDisplayID() };
    // SAFETY: the same query, for the live display id above.
    let bounds = unsafe { CGDisplayBounds(display) };
    (bounds.size.height > 0.0).then_some(bounds.size.height)
}

/// The display holding the given rectangle's centre.
pub(crate) fn display_for_rect(rect: CGRect) -> Option<(CGDirectDisplayID, CGRect)> {
    display_for_point(rect.origin.x + rect.size.width / 2.0, rect.origin.y + rect.size.height / 2.0)
}

/// Every active display, with bounds in screen coordinates.
pub(crate) fn active_displays() -> Vec<(CGDirectDisplayID, CGRect)> {
    let mut list = [0u32; 16];
    let mut count: u32 = 0;
    // SAFETY: the array has room for 16 displays and the count pointer is a live local.
    let result = unsafe { CGGetActiveDisplayList(list.len() as u32, list.as_mut_ptr(), &mut count) };
    if result != 0 {
        return Vec::new();
    }
    list[..count.min(list.len() as u32) as usize]
        .iter()
        // SAFETY: every id came from the call above, so it names a live display.
        .map(|display| (*display, unsafe { CGDisplayBounds(*display) }))
        .collect()
}

/// Whether the process already holds the screen-recording permission.
pub(crate) fn screen_capture_allowed() -> bool {
    // SAFETY: a plain query.
    unsafe { CGPreflightScreenCaptureAccess() }
}

/// Asks for the screen-recording permission (shows the system prompt once).
pub(crate) fn request_screen_capture() -> bool {
    // SAFETY: a plain request; macOS shows its own prompt.
    unsafe { CGRequestScreenCaptureAccess() }
}

/// Copy of the on-screen pixels in `rect`, as BGRA rows with no padding.
pub(crate) struct ScreenPixels {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) bgra: Vec<u8>,
}

/// Captures a rectangle of the screen. `below_window` is the window that is left out of
/// the capture (everything on screen behind it is captured instead); 0 captures the
/// whole rect as it appears.
pub(crate) fn capture_rect(rect: CGRect, below_window: CGWindowID) -> Option<ScreenPixels> {
    let width = rect.size.width.round().max(1.0) as usize;
    let height = rect.size.height.round().max(1.0) as usize;
    capture_rect_scaled(rect, width, height, below_window, false)
}

/// Captures the same rectangle, drawn into an image of the given pixel size.
pub(crate) fn capture_rect_scaled(
    rect: CGRect,
    width: usize,
    height: usize,
    below_window: CGWindowID,
    nominal: bool,
) -> Option<ScreenPixels> {
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return None;
    }
    let (mut option, window) = if below_window == 0 {
        (IMAGE_DEFAULT, NULL_WINDOW_ID)
    } else {
        (IMAGE_DEFAULT, below_window)
    };
    if nominal {
        option |= IMAGE_NOMINAL_RESOLUTION;
    }
    let list_option = if below_window == 0 { LIST_ON_SCREEN_ONLY } else { LIST_ON_SCREEN_BELOW_WINDOW };
    // SAFETY: the requested rect is a plain value; the returned image is owned here.
    let image = CGImageGuard(unsafe { CGWindowListCreateImage(rect, list_option, window, option) });
    if image.0.is_null() {
        return None;
    }
    let mut bgra = vec![0u8; width * height * 4];
    // SAFETY: the colour space and context are created for this buffer; both are released below.
    unsafe {
        let space = CGColorSpaceCreateDeviceRGB();
        if space.is_null() {
            return None;
        }
        let context = CGBitmapContextCreate(
            bgra.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            space,
            BITMAP_BGRA,
        );
        CGColorSpaceRelease(space);
        if context.is_null() {
            return None;
        }
        CGContextDrawImage(context, CGRect::new(0.0, 0.0, width as f64, height as f64), image.0);
        CGContextRelease(context);
    }
    Some(ScreenPixels { width, height, bgra })
}

/// Posts a mouse click at a screen point.
pub(crate) fn post_click(point: CGPoint) {
    // SAFETY: events are created for this call, posted to the HID tap and released here.
    unsafe {
        let source = CGEventSourceCreate(EVENT_SOURCE_COMBINED);
        for mouse_type in [MOUSE_EVENT_LEFT_DOWN, MOUSE_EVENT_LEFT_UP] {
            let event = CGEventCreateMouseEvent(source, mouse_type, point, MOUSE_BUTTON_LEFT);
            if !event.is_null() {
                CGEventPost(HID_EVENT_TAP, event);
                CFRelease(event.cast_const());
            }
        }
        if !source.is_null() {
            CFRelease(source.cast_const());
        }
    }
}

/// Posts a key press/release pair for a virtual key.
pub(crate) fn post_key(keycode: u16, down: bool) {
    // SAFETY: the event is created for this call, posted and released here.
    unsafe {
        let event = CGEventCreateKeyboardEvent(std::ptr::null_mut(), keycode, down);
        if !event.is_null() {
            CGEventPost(HID_EVENT_TAP, event);
            CFRelease(event.cast_const());
        }
    }
}

/// Posts one of the media keys (`NX_KEYTYPE_*`), the events the keyboard's own
/// play/pause, previous and next keys send.
///
/// These are system-defined events rather than virtual keys, so they are built through
/// AppKit: the key code sits in the high half of `data1` and the press/release phase in the
/// low half, exactly as the hardware sends them.
pub(crate) fn post_media_key(code: u32, down: bool) {
    /// `NSEventTypeSystemDefined`.
    const SYSTEM_DEFINED: u64 = 14;
    /// `NX_SUBTYPE_AUX_CONTROL_BUTTONS`.
    const AUX_CONTROL_BUTTONS: i16 = 8;
    /// The phase bits the media keys carry inside `data1`.
    const PHASE_DOWN: i64 = 0x0A00;
    const PHASE_UP: i64 = 0x0B00;

    let Some(class) = super::objc::class("NSEvent") else {
        return;
    };
    let phase = if down { PHASE_DOWN } else { PHASE_UP };
    let data1 = (i64::from(code) << 16) | phase;
    // SAFETY: the argument types match the class method's signature; the returned event is
    // autoreleased and is only read here, then posted through Core Graphics.
    let event: *mut objc2::runtime::AnyObject = unsafe {
        objc2::msg_send![
            class,
            otherEventWithType: SYSTEM_DEFINED,
            location: CGPoint { x: 0.0, y: 0.0 },
            modifierFlags: 0u64,
            timestamp: 0.0f64,
            windowNumber: 0isize,
            context: std::ptr::null_mut::<objc2::runtime::AnyObject>(),
            subtype: AUX_CONTROL_BUTTONS,
            data1: data1,
            data2: -1isize
        ]
    };
    if event.is_null() {
        return;
    }
    // SAFETY: `CGEvent` on a live event returns the event Core Graphics posts; it stays owned
    // by the AppKit event, which is alive for this call.
    let posted: CGEventRef = unsafe { objc2::msg_send![event, CGEvent] };
    if !posted.is_null() {
        // SAFETY: the event is live, and the HID tap is where real media keys arrive.
        unsafe { CGEventPost(HID_EVENT_TAP, posted) };
    }
}

/// The modifier flags currently held down.
pub(crate) fn current_modifier_flags() -> u64 {
    // SAFETY: a plain state query.
    unsafe { CGEventSourceFlagsState(EVENT_SOURCE_COMBINED) }
}

/// `kCGAnyInputEventType`: every keyboard, mouse and tablet event.
pub(crate) const ANY_INPUT_EVENT_TYPE: u32 = u32::MAX;

/// Reads a signed 32-bit integer written by `proc_pidinfo`-style calls.
pub(crate) fn int_from_c_void(value: *const core::ffi::c_void) -> Option<i64> {
    if value.is_null() {
        return None;
    }
    // SAFETY: callers pass pointers to a C `int` they own.
    Some(i64::from(unsafe { *value.cast::<i32>() }))
}

/// `kCFNumberIntType` for probing small integer values.
pub(crate) const NUMBER_SMALL_INT: i64 = NUMBER_INT;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::audio::{AudioDevices, OutputRole};

    /// `NX_KEYTYPE_SOUND_UP` / `SOUND_DOWN`: the volume keys, whose effect the test can read.
    const KEY_SOUND_UP: u32 = 0;

    #[test]
    #[ignore = "posts a real volume key and needs an app the system trusts"]
    fn a_posted_media_key_reaches_the_system() {
        let Ok(device) = AudioDevices::open() else {
            return;
        };
        let Ok(output) = device.default_output(OutputRole::Multimedia) else {
            return;
        };
        let Ok(volume) = output.volume() else {
            return;
        };
        let before = volume.level().expect("the output reports its volume");
        post_media_key(KEY_SOUND_UP, true);
        post_media_key(KEY_SOUND_UP, false);
        std::thread::sleep(std::time::Duration::from_millis(400));
        let after = volume.level().expect("the output reports its volume");
        assert!(after > before, "the key was dropped: {before} -> {after}");
        let _ = volume.set_level(before);
    }
}
