use tauri::WebviewWindow;

/// WebView2's memory policy has no macOS counterpart: on macOS the command answers "nothing to
/// do" so the same front-end can call it on both platforms.
#[cfg(not(windows))]
#[tauri::command]
pub fn set_island_webview_memory_low(_window: WebviewWindow, _low: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
#[tauri::command]
pub fn set_island_webview_memory_low(window: WebviewWindow, low: bool) -> Result<(), String> {
    crate::win32::webview_memory::set_low(&window, low)
}
