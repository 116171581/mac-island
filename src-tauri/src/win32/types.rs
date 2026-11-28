//! Plain values the rest of the crate shares with the native layer.
//!
//! The Windows build takes them straight from the `windows` crate; `mac/types.rs`
//! describes the same names for Core Graphics windows and screen coordinates.

pub(crate) use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
pub(crate) use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VIRTUAL_KEY,
    VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
};
pub(crate) use windows::Win32::UI::WindowsAndMessaging::{WM_APP, WM_CLIPBOARDUPDATE, WM_HOTKEY};
