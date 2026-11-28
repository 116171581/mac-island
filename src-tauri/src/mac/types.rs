//! Plain values the rest of the crate shares with the native layer.
//!
//! The Windows build gets these from the `windows` crate; on macOS the same names
//! describe Core Graphics window numbers and screen coordinates, so the callers
//! (island geometry, hotkey windows, clipboard history) stay unchanged.
//!
//! 名字与 Windows 侧一一对应（`HWND` / `RECT` / `WPARAM` …），共享代码两边同名，
//! 所以这里不跟随 Rust 的驼峰命名。
#![allow(non_camel_case_types, clippy::upper_case_acronyms)]

/// A window, identified by its Core Graphics window number.
///
/// The Windows build passes an `HWND` pointer around; macOS has no such handle, so
/// the number is stored in the same pointer-sized slot. The representation keeps the
/// callers' `.0 as isize` / `HWND(number as *mut _)` round trips working.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct HWND(pub(crate) *mut core::ffi::c_void);

// SAFETY: the value is a plain window number; every call that uses it resolves the
// window again on the calling thread and fails harmlessly once it is gone.
unsafe impl Send for HWND {}
// SAFETY: see the `Send` impl above.
unsafe impl Sync for HWND {}

impl HWND {
    /// The Core Graphics window number, or `None` for an empty handle.
    pub(crate) fn number(&self) -> Option<u32> {
        if self.0.is_null() {
            return None;
        }
        u32::try_from(self.0 as usize as u64).ok()
    }

    /// Windows callers ask this before any native call; macOS keeps the same spelling.
    pub(crate) fn is_invalid(&self) -> bool {
        self.0.is_null()
    }

    pub(crate) fn from_number(number: u32) -> Self {
        Self(number as usize as *mut core::ffi::c_void)
    }
}

/// A point in screen coordinates: origin at the top left of the main display, y down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct POINT {
    pub(crate) x: i32,
    pub(crate) y: i32,
}

/// A rectangle in screen coordinates: origin at the top left of the main display, y down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RECT {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

/// Hotkey modifiers, in the numbering the settings pages store (`MOD_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HOT_KEY_MODIFIERS(pub(crate) u32);

pub(crate) const MOD_ALT: HOT_KEY_MODIFIERS = HOT_KEY_MODIFIERS(0x0001);
pub(crate) const MOD_CONTROL: HOT_KEY_MODIFIERS = HOT_KEY_MODIFIERS(0x0002);
pub(crate) const MOD_SHIFT: HOT_KEY_MODIFIERS = HOT_KEY_MODIFIERS(0x0004);
pub(crate) const MOD_WIN: HOT_KEY_MODIFIERS = HOT_KEY_MODIFIERS(0x0008);

/// A key in the numbering the settings recorder stores (Windows virtual keys).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VIRTUAL_KEY(pub(crate) u16);

pub(crate) const VK_MEDIA_NEXT_TRACK: VIRTUAL_KEY = VIRTUAL_KEY(0xB0);
pub(crate) const VK_MEDIA_PREV_TRACK: VIRTUAL_KEY = VIRTUAL_KEY(0xB1);
pub(crate) const VK_MEDIA_PLAY_PAUSE: VIRTUAL_KEY = VIRTUAL_KEY(0xB3);

/// Window-message values; the hotkey and clipboard modules route on them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WPARAM(pub(crate) usize);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LPARAM(pub(crate) isize);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LRESULT(pub(crate) isize);

pub(crate) const WM_APP: u32 = 0x8000;
pub(crate) const WM_HOTKEY: u32 = 0x0312;
pub(crate) const WM_CLIPBOARDUPDATE: u32 = 0x031D;

/// The clipboard listener posts this to its window when the pasteboard changes.
pub(crate) const CLIPBOARD_CHANGED_MESSAGE: u32 = WM_CLIPBOARDUPDATE;
