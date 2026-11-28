//! Message-only windows.
//!
//! The Windows build gives each global-hotkey owner a hidden window with its own
//! message loop; macOS has no equivalent, because a Carbon hotkey needs no window.
//! The same shape is emulated here: a window number maps to a channel, the owning
//! thread runs [`run_message_loop`] and every posted message is dispatched to the
//! registered class, so the modules that use this stay unchanged.

use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{channel, Receiver, Sender, TryRecvError},
        Mutex, OnceLock,
    },
};

use super::types::{HWND, LPARAM, LRESULT, WPARAM};

/// Windows' module handle; nothing to hand out on macOS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HINSTANCE(pub(crate) isize);

/// Implemented by the modules that own a hidden window.
pub(crate) trait WindowMessages {
    fn handle(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT>;
}

type Handler = fn(HWND, u32, WPARAM, LPARAM) -> Option<LRESULT>;

struct Posted {
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
}

struct Registered {
    class: String,
    sender: Sender<Posted>,
}

fn classes() -> &'static Mutex<HashMap<String, Handler>> {
    static CLASSES: OnceLock<Mutex<HashMap<String, Handler>>> = OnceLock::new();
    CLASSES.get_or_init(Mutex::default)
}

fn windows() -> &'static Mutex<HashMap<u32, Registered>> {
    static WINDOWS: OnceLock<Mutex<HashMap<u32, Registered>>> = OnceLock::new();
    WINDOWS.get_or_init(Mutex::default)
}

thread_local! {
    /// The channel of the window this thread created; one per message-loop thread.
    static INBOX: RefCell<Option<(u32, Receiver<Posted>)>> = const { RefCell::new(None) };
}

fn next_window_number() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(0x4659_0000);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Windows' `GetModuleHandleW`; a fixed token keeps the callers' plumbing intact.
pub(crate) fn module_instance() -> Result<HINSTANCE, String> {
    Ok(HINSTANCE(0))
}

/// Records the handler for a window class.
pub(crate) fn register_class<H: WindowMessages>(_instance: HINSTANCE, name: &str) -> Result<(), String> {
    classes()
        .lock()
        .map_err(|_| "the window class table is poisoned".to_string())?
        .insert(name.to_string(), H::handle);
    Ok(())
}

/// Creates the hidden window and leaves its inbox with this thread.
pub(crate) fn create_message_only_window(
    _instance: HINSTANCE,
    class: &str,
    _title: &str,
) -> Result<HWND, String> {
    let known = classes()
        .lock()
        .map_err(|_| "the window class table is poisoned".to_string())?
        .contains_key(class);
    if !known {
        return Err(format!("window class {class} is not registered"));
    }
    let (sender, receiver) = channel();
    let number = next_window_number();
    windows()
        .lock()
        .map_err(|_| "the window table is poisoned".to_string())?
        .insert(number, Registered { class: class.to_string(), sender });
    let replaced = INBOX.with(|inbox| inbox.borrow_mut().replace((number, receiver)));
    if replaced.is_some() {
        return Err("this thread already runs a message window".to_string());
    }
    Ok(HWND::from_number(number))
}

/// Drops the window; the loop thread then sees its channel close.
pub(crate) fn destroy_window(window: HWND) -> Result<(), String> {
    let Some(number) = window.number() else {
        return Ok(());
    };
    windows()
        .lock()
        .map_err(|_| "the window table is poisoned".to_string())?
        .remove(&number);
    Ok(())
}

/// Forgets a window class.
pub(crate) fn unregister_class(_instance: HINSTANCE, name: &str) -> Result<(), String> {
    classes()
        .lock()
        .map_err(|_| "the window class table is poisoned".to_string())?
        .remove(name);
    Ok(())
}

/// Posts a message with no payload.
pub(crate) fn post_message(window: HWND, message: u32) -> Result<(), String> {
    post_message_with(window, message, WPARAM(0), LPARAM(0))
}

/// Posts a message, from any thread.
pub(crate) fn post_message_with(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Result<(), String> {
    let number = window.number().ok_or_else(|| "the window handle is empty".to_string())?;
    let sender = windows()
        .lock()
        .map_err(|_| "the window table is poisoned".to_string())?
        .get(&number)
        .map(|entry| entry.sender.clone())
        .ok_or_else(|| "the window is gone".to_string())?;
    sender
        .send(Posted { message, wparam, lparam })
        .map_err(|_| "the window's thread has stopped".to_string())
}

fn dispatch(number: u32, posted: Posted) {
    let class = windows()
        .lock()
        .ok()
        .and_then(|table| table.get(&number).map(|entry| entry.class.clone()));
    let Some(class) = class else {
        return;
    };
    let handler = classes().lock().ok().and_then(|table| table.get(&class).copied());
    if let Some(handler) = handler {
        handler(HWND::from_number(number), posted.message, posted.wparam, posted.lparam);
    }
}

/// Runs until the thread's window is destroyed.
pub(crate) fn run_message_loop() {
    let inbox = INBOX.with(|inbox| inbox.borrow_mut().take());
    let Some((number, receiver)) = inbox else {
        return;
    };
    loop {
        match receiver.recv() {
            Ok(posted) => dispatch(number, posted),
            Err(_) => break,
        }
    }
}

/// Drains everything posted so far, used by the frame-driven paths.
pub(crate) fn dispatch_pending_messages() {
    INBOX.with(|inbox| {
        let borrow = inbox.borrow();
        let Some((number, receiver)) = borrow.as_ref() else {
            return;
        };
        loop {
            match receiver.try_recv() {
                Ok(posted) => dispatch(*number, posted),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
    });
}
