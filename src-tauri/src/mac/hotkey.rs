//! System-wide hotkeys through Carbon's `RegisterEventHotKey`, which is the same
//! mechanism the system uses for its own shortcuts. A press is routed to the message
//! window that registered the combination, exactly like `WM_HOTKEY` on Windows.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use super::{
    keycodes, message_window,
    types::{HWND, LPARAM, WPARAM, WM_HOTKEY},
};

type OSStatus = i32;
type EventTargetRef = *mut core::ffi::c_void;
type EventHandlerRef = *mut core::ffi::c_void;
type EventHotKeyRef = *mut core::ffi::c_void;
type EventRef = *mut core::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct EventTypeSpec {
    event_class: u32,
    event_kind: u32,
}

/// `kEventClassKeyboard`.
const EVENT_CLASS_KEYBOARD: u32 = fourcc(b"keyb");
/// `kEventHotKeyPressed`.
const EVENT_HOTKEY_PRESSED: u32 = 5;
/// `kEventParamDirectObject`.
const PARAM_DIRECT_OBJECT: u32 = fourcc(b"----");
/// `typeEventHotKeyID`.
const TYPE_EVENT_HOTKEY_ID: u32 = fourcc(b"hkid");
/// The signature every one of the app's hotkeys carries.
const SIGNATURE: u32 = fourcc(b"FLYI");

const fn fourcc(bytes: &[u8; 4]) -> u32 {
    ((bytes[0] as u32) << 24) | ((bytes[1] as u32) << 16) | ((bytes[2] as u32) << 8) | bytes[3] as u32
}

// Carbon's modifier masks.
const CMD_KEY: u32 = 1 << 8;
const SHIFT_KEY: u32 = 1 << 9;
const OPTION_KEY: u32 = 1 << 11;
const CONTROL_KEY: u32 = 1 << 12;

const NO_ERR: OSStatus = 0;
/// `eventHotKeyExistsErr`.
const HOTKEY_EXISTS_ERR: OSStatus = -9878;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn RegisterEventHotKey(
        key_code: u32,
        modifiers: u32,
        hot_key_id: EventHotKeyID,
        target: EventTargetRef,
        options: u32,
        out: *mut EventHotKeyRef,
    ) -> OSStatus;
    fn UnregisterEventHotKey(reference: EventHotKeyRef) -> OSStatus;
    fn GetApplicationEventTarget() -> EventTargetRef;
    fn InstallEventHandler(
        target: EventTargetRef,
        handler: unsafe extern "C" fn(*mut core::ffi::c_void, EventRef, *mut core::ffi::c_void) -> OSStatus,
        types: usize,
        specs: *const EventTypeSpec,
        user: *mut core::ffi::c_void,
        out: *mut EventHandlerRef,
    ) -> OSStatus;
    fn GetEventParameter(
        event: EventRef,
        name: u32,
        desired_type: u32,
        actual_type: *mut u32,
        buffer_size: usize,
        actual_size: *mut usize,
        buffer: *mut core::ffi::c_void,
    ) -> OSStatus;
}

/// One registered combination: who owns it and the reference to release.
///
/// The reference is kept as a plain integer so the table can be shared between
/// threads; it is only ever handed back to `UnregisterEventHotKey` on the main thread.
struct Registration {
    window: HWND,
    reference: usize,
}

fn registrations() -> &'static Mutex<HashMap<i32, Registration>> {
    static TABLE: OnceLock<Mutex<HashMap<i32, Registration>>> = OnceLock::new();
    TABLE.get_or_init(Mutex::default)
}

/// Installs the shared handler once, on first use.
fn ensure_handler() -> Result<(), String> {
    static HANDLER: OnceLock<Result<(), String>> = OnceLock::new();
    HANDLER
        .get_or_init(|| {
            let specs = [EventTypeSpec { event_class: EVENT_CLASS_KEYBOARD, event_kind: EVENT_HOTKEY_PRESSED }];
            let mut reference: EventHandlerRef = std::ptr::null_mut();
            // SAFETY: the target is the application's own event target and the handler
            // lives for the process's lifetime; the out pointer is a live local.
            let status = unsafe {
                InstallEventHandler(
                    GetApplicationEventTarget(),
                    on_hotkey,
                    specs.len(),
                    specs.as_ptr(),
                    std::ptr::null_mut(),
                    &mut reference,
                )
            };
            if status == NO_ERR {
                Ok(())
            } else {
                Err(format!("could not install the hotkey handler (status {status})"))
            }
        })
        .clone()
}

/// Called on the main thread for every registered combination.
///
/// SAFETY: Carbon calls this with a live event and a user pointer that is always null.
unsafe extern "C" fn on_hotkey(_handler: *mut core::ffi::c_void, event: EventRef, _user: *mut core::ffi::c_void) -> OSStatus {
    let mut id = EventHotKeyID::default();
    // SAFETY: `event` is a live hotkey event and the out pointer is a live local of
    // exactly the requested type and size.
    let status = unsafe {
        GetEventParameter(
            event,
            PARAM_DIRECT_OBJECT,
            TYPE_EVENT_HOTKEY_ID,
            std::ptr::null_mut(),
            std::mem::size_of::<EventHotKeyID>(),
            std::ptr::null_mut(),
            (&raw mut id).cast(),
        )
    };
    if status != NO_ERR {
        return NO_ERR;
    }
    let window = registrations()
        .lock()
        .ok()
        .and_then(|table| table.get(&(id.id as i32)).map(|entry| entry.window));
    if let Some(window) = window {
        let _ = message_window::post_message_with(
            window,
            WM_HOTKEY,
            WPARAM(id.id as usize),
            LPARAM(0),
        );
    }
    NO_ERR
}

/// Releases one registration; the pointer came from a successful `RegisterEventHotKey`.
fn release(reference: usize) -> OSStatus {
    // SAFETY: the value came from `RegisterEventHotKey` and is released exactly once.
    unsafe { UnregisterEventHotKey(reference as EventHotKeyRef) }
}

fn carbon_modifiers(modifiers: u32) -> u32 {
    let mut carbon = 0;
    if modifiers & super::types::MOD_WIN.0 != 0 {
        carbon |= CMD_KEY;
    }
    if modifiers & super::types::MOD_ALT.0 != 0 {
        carbon |= OPTION_KEY;
    }
    if modifiers & super::types::MOD_CONTROL.0 != 0 {
        carbon |= CONTROL_KEY;
    }
    if modifiers & super::types::MOD_SHIFT.0 != 0 {
        carbon |= SHIFT_KEY;
    }
    carbon
}

/// Registers `id` for `window`; the press arrives as `WM_HOTKEY` with `id` as `wparam`.
pub(crate) fn register(window: HWND, id: i32, modifiers: u32, key_code: u32) -> Result<(), String> {
    ensure_handler()?;
    let Some(code) = keycodes::carbon_key_code(key_code as u16) else {
        return Err(format!("key code {key_code} has no macOS equivalent"));
    };
    let mut reference: EventHotKeyRef = std::ptr::null_mut();
    let hot_key_id = EventHotKeyID { signature: SIGNATURE, id: id as u32 };
    // SAFETY: the target is the application's event target and the out pointer is a live local.
    let status = unsafe {
        RegisterEventHotKey(u32::from(code), carbon_modifiers(modifiers), hot_key_id, GetApplicationEventTarget(), 0, &mut reference)
    };
    if status != NO_ERR {
        if status == HOTKEY_EXISTS_ERR {
            return Err("another application already uses this combination".to_string());
        }
        return Err(format!("could not register the shortcut (status {status})"));
    }
    if let Ok(mut table) = registrations().lock() {
        if let Some(previous) = table.insert(id, Registration { window, reference: reference as usize }) {
            release(previous.reference);
        }
    }
    Ok(())
}

/// Releases the combination `id` held by `window`.
pub(crate) fn unregister(window: HWND, id: i32) -> Result<(), String> {
    let removed = registrations()
        .lock()
        .map_err(|_| "the hotkey table is poisoned".to_string())?
        .remove(&id);
    let Some(entry) = removed else {
        return Ok(());
    };
    if entry.window != window {
        // Put back what another window owns; the caller's id is simply not registered.
        if let Ok(mut table) = registrations().lock() {
            table.insert(id, entry);
        }
        return Ok(());
    }
    let status = release(entry.reference);
    if status == NO_ERR {
        Ok(())
    } else {
        Err(format!("could not release the shortcut (status {status})"))
    }
}
