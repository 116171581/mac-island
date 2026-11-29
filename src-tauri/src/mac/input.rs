//! Keyboard and mouse state, and synthesized input.

use std::thread;
use std::time::Duration;

use super::{
    ffi,
    keycodes,
    objc,
    window,
    types::{HWND, POINT, VIRTUAL_KEY},
};

/// `kCGEventFlagMaskShift` and friends, as the modifier check needs them.
const FLAG_SHIFT: u64 = ffi::FLAG_SHIFT;
const FLAG_CONTROL: u64 = ffi::FLAG_CONTROL;
const FLAG_ALTERNATE: u64 = ffi::FLAG_ALTERNATE;
const FLAG_COMMAND: u64 = ffi::FLAG_COMMAND;

/// Whether the left mouse button is physically held right now.
pub(crate) fn is_left_button_down() -> bool {
    pressed_buttons() & 1 != 0
}

/// Whether any mouse button is physically held right now.
pub(crate) fn is_any_button_down() -> bool {
    pressed_buttons() != 0
}

/// Seconds since the session's last input event, whatever it was.
///
/// The glass uses it to tell "the user is doing something, so the screen behind the island may be
/// changing" from "nobody is here": reading the screen has to stop in the second case, or macOS
/// keeps showing its screen-recording indicator and the capture burns power for a picture that
/// cannot have moved.
pub(crate) fn seconds_since_input() -> f64 {
    // SAFETY: a plain query of the session's event source; the answer is a plain interval.
    unsafe { ffi::CGEventSourceSecondsSinceLastEventType(ffi::EVENT_SOURCE_COMBINED, ffi::ANY_INPUT_EVENT_TYPE) }
}

/// Whether a modifier that starts a system gesture (Control, Option or Command) is held.
pub(crate) fn is_shortcut_modifier_down() -> bool {
    let flags = ffi::current_modifier_flags();
    flags & (FLAG_CONTROL | FLAG_ALTERNATE | FLAG_COMMAND) != 0
}

/// Whether Shift is held, for the drag-then-move gesture.
pub(crate) fn is_shift_down() -> bool {
    ffi::current_modifier_flags() & FLAG_SHIFT != 0
}

fn pressed_buttons() -> usize {
    objc::guarded(|| {
        let Some(class) = objc::class("NSEvent") else {
            return 0;
        };
        // SAFETY: `pressedMouseButtons` is a class method returning a bit mask.
        unsafe { objc2::msg_send![class, pressedMouseButtons] }
    })
    .unwrap_or(0)
}

/// Why a click on `target` would go wrong, or `None` when it is safe.
pub(crate) fn click_block_reason(target: HWND, point: POINT) -> Option<&'static str> {
    if target.is_invalid() || window::foreground_window() != target {
        return Some("target is not foreground");
    }
    if is_any_button_down() {
        return Some("mouse button is held");
    }
    if is_shortcut_modifier_down() || is_shift_down() {
        return Some("modifier key is held");
    }
    let Some(rect) = window::window_rect(target) else {
        return Some("target has no window");
    };
    if point.x < rect.left || point.x >= rect.right || point.y < rect.top || point.y >= rect.bottom {
        return Some("point is covered by another window");
    }
    None
}

/// Clicks the requested foreground window, leaving active mouse or keyboard gestures alone.
pub(crate) fn click_in_foreground(target: HWND, point: POINT) -> bool {
    if click_block_reason(target, point).is_some() {
        return false;
    }
    let Some(previous) = window::cursor_position() else {
        return false;
    };
    ffi::post_click(ffi::CGPoint { x: f64::from(point.x), y: f64::from(point.y) });
    thread::sleep(Duration::from_millis(45));
    // The pointer is left where it was: macOS has no cheap "put it back without a
    // visible jump", and stealing the cursor is worse than leaving it.
    let _ = previous;
    true
}

/// Synthesizes a key press, as if typed on the keyboard.
pub(crate) fn send_key_down(key: VIRTUAL_KEY) {
    let Some(code) = keycodes::carbon_key_code(key.0) else {
        return;
    };
    ffi::post_key(code, true);
}

/// Synthesizes a key release.
pub(crate) fn send_key_up(key: VIRTUAL_KEY) {
    let Some(code) = keycodes::carbon_key_code(key.0) else {
        return;
    };
    ffi::post_key(code, false);
}

/// Whether the system lets this app synthesize input; media keys and hotkeys need it.
pub(crate) fn is_trusted() -> bool {
    ffi::is_process_trusted()
}

/// Asks for that switch; the system shows the prompt and lists the app in System Settings.
pub(crate) fn request_trust() -> bool {
    ffi::request_process_trust()
}
